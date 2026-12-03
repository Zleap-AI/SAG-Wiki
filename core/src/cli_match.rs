use crate::{protocol::*, sag_mcp::SagTools, store};
use anyhow::{bail, Context, Result};
use ignore::WalkState;
use memchr::{memchr2, memmem::Finder};
use regex::{Regex, RegexSet, RegexSetBuilder};
use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
};

struct Pattern {
    first: Regex,
    following: Option<Regex>,
}

enum FilePrefilter {
    None,
    Empty,
    Memmem(Finder<'static>),
    RegexSet(RegexSet),
}

impl FilePrefilter {
    fn might_match(&self, body: &str) -> bool {
        match self {
            Self::None => true,
            Self::Empty => false,
            Self::Memmem(finder) => finder.find(body.as_bytes()).is_some(),
            Self::RegexSet(set) => set.is_match(body),
        }
    }
}

enum LineMatcher {
    Empty,
    Memmem(Finder<'static>),
    RegexSet(RegexSet),
    Fallback,
}

struct Matcher {
    patterns: Vec<Pattern>,
    file_prefilter: FilePrefilter,
    line_matcher: LineMatcher,
}

impl Matcher {
    fn new(request: &MatchRequest) -> Result<Self> {
        if request.patterns.iter().any(|p| p.chars().count() > 2000)
            || request.patterns.iter().map(String::len).sum::<usize>() > 16 * 1024
        {
            bail!("单个匹配条件最多 2000 字符，条件总大小最多 16 KiB")
        }
        let mut patterns = vec![];
        let mut prefilter_sources = vec![];
        let mut can_prefilter = true;
        let mut line_sources = vec![];
        let mut fixed_single: Option<String> = None;
        let mut seen = std::collections::HashSet::new();
        for pattern in &request.patterns {
            if !seen.insert(pattern) {
                continue;
            }
            if pattern.is_empty() && request.options.word_regexp && !request.options.line_regexp {
                continue;
            }
            if matches!(request.mode, MatchMode::Fixed) && !request.options.ignore_case {
                if fixed_single.is_none() && patterns.is_empty() {
                    fixed_single = Some(pattern.clone());
                } else {
                    fixed_single = None;
                }
            } else {
                fixed_single = None;
            }
            let raw_source = match request.mode {
                MatchMode::Regex => pattern.clone(),
                MatchMode::Fixed => regex::escape(pattern),
            };
            if matches!(request.mode, MatchMode::Regex)
                && (raw_source.contains(r"\A") || raw_source.contains(r"\z"))
            {
                // Whole-file multiline prefiltering cannot represent per-line \A/\z anchors safely.
                can_prefilter = false;
            }
            // Normalize flags and comments before adding boundaries around the user's expression.
            let source = regex_syntax::ParserBuilder::new()
                .case_insensitive(request.options.ignore_case)
                .build()
                .parse(&raw_source)
                .context("正则表达式无效")?
                .to_string();
            // Whole-file prefilter expression parsed with multi_line + crlf so ^ and $
            // match individual lines inside both LF and CRLF files rather than \A/\z.
            let prefilter_source = regex_syntax::ParserBuilder::new()
                .case_insensitive(request.options.ignore_case)
                .multi_line(true)
                .crlf(true)
                .build()
                .parse(&raw_source)
                .context("正则表达式无效")?
                .to_string();
            let compile = |s: &str| Regex::new(s).context("正则表达式无效");
            let (first, following, line_expr) = if request.options.line_regexp {
                (
                    compile(&format!("^({source})$"))?,
                    None,
                    format!("^(?:{source})$"),
                )
            } else if request.options.word_regexp {
                // Capture only the pattern; boundaries must also work for punctuation patterns such as @.
                (
                    compile(&format!(
                        r"(?:^|[^\p{{L}}\p{{N}}_])({source})(?:$|[^\p{{L}}\p{{N}}_])"
                    ))?,
                    Some(compile(&format!(
                        r"[^\p{{L}}\p{{N}}_]({source})(?:$|[^\p{{L}}\p{{N}}_])"
                    ))?),
                    format!(r"(?:^|[^\p{{L}}\p{{N}}_])(?:{source})(?:$|[^\p{{L}}\p{{N}}_])"),
                )
            } else {
                (compile(&format!("({source})"))?, None, source.clone())
            };
            prefilter_sources.push(prefilter_source);
            line_sources.push(line_expr);
            patterns.push(Pattern { first, following });
        }

        let file_prefilter = if patterns.is_empty() {
            FilePrefilter::Empty
        } else if !can_prefilter {
            FilePrefilter::None
        } else if let Some(ref lit) = fixed_single {
            FilePrefilter::Memmem(Finder::new(lit.as_bytes()).into_owned())
        } else {
            match RegexSetBuilder::new(&prefilter_sources).build() {
                Ok(set) => FilePrefilter::RegexSet(set),
                Err(_) => FilePrefilter::None,
            }
        };

        let line_matcher = if patterns.is_empty() {
            LineMatcher::Empty
        } else if let Some(lit) =
            fixed_single.filter(|_| !request.options.word_regexp && !request.options.line_regexp)
        {
            LineMatcher::Memmem(Finder::new(lit.as_bytes()).into_owned())
        } else {
            match RegexSetBuilder::new(&line_sources).build() {
                Ok(set) => LineMatcher::RegexSet(set),
                Err(_) => LineMatcher::Fallback,
            }
        };

        Ok(Self {
            patterns,
            file_prefilter,
            line_matcher,
        })
    }

    #[inline]
    fn might_match_file(&self, body: &str) -> bool {
        self.file_prefilter.might_match(body)
    }

    #[inline]
    fn is_match_line(&self, line: &str) -> bool {
        match &self.line_matcher {
            LineMatcher::Empty => false,
            LineMatcher::Memmem(finder) => finder.find(line.as_bytes()).is_some(),
            LineMatcher::RegexSet(set) => set.is_match(line),
            LineMatcher::Fallback => self.patterns.iter().any(|p| p.first.is_match(line)),
        }
    }

    fn find(&self, line: &str, from: usize) -> Option<Range<usize>> {
        self.patterns
            .iter()
            .filter_map(|p| {
                let (regex, start) = if from > 0 {
                    if let Some(following) = &p.following {
                        (
                            following,
                            line[..from].char_indices().next_back().unwrap().0,
                        )
                    } else {
                        (&p.first, from)
                    }
                } else {
                    (&p.first, 0)
                };
                regex.captures_at(line, start)?.get(1).map(|m| m.range())
            })
            .min_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)))
    }
}

/// Fast byte-level line iterator using SIMD memchr2; avoids char_checkpoints overhead.
fn iter_lines(body: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let bytes = body.as_bytes();
    let mut start = 0usize;
    std::iter::from_fn(move || {
        if start >= bytes.len() {
            return None;
        }
        match memchr2(b'\n', b'\r', &bytes[start..]) {
            Some(rel) => {
                let end = start + rel;
                let next = if bytes[end] == b'\r' && bytes.get(end + 1) == Some(&b'\n') {
                    end + 2
                } else {
                    end + 1
                };
                let span = (start, end);
                start = next;
                Some(span)
            }
            None => {
                let span = (start, bytes.len());
                start = bytes.len();
                Some(span)
            }
        }
    })
}

struct ContextGroup {
    first: usize,
    last: usize,
    bytes: Range<usize>,
    matched: Vec<usize>,
}

// All workers share the response budget before they retain a result.
struct MatchBudget {
    used: Mutex<usize>,
    truncated: AtomicBool,
}

impl MatchBudget {
    fn accept(&self, value: &impl serde::Serialize) -> bool {
        let mut used = self.used.lock().unwrap();
        if self.truncated.load(Ordering::Relaxed) {
            return false;
        }
        let size = serde_json::to_vec(value)
            .expect("match output is serializable")
            .len()
            + 1;
        if *used + size > MAX_RESPONSE as usize - 1024 {
            self.truncated.store(true, Ordering::Relaxed);
            return false;
        }
        *used += size;
        true
    }

    // Reject oversized passages before copying them into the output structure.
    fn fits_content(&self, content: &str) -> bool {
        if content.len() > MAX_RESPONSE as usize - 1024 {
            self.truncated.store(true, Ordering::Relaxed);
            return false;
        }
        !self.truncated.load(Ordering::Relaxed)
    }
}

pub(crate) fn path_filter_matches(pattern: &glob::Pattern, relative: &Path) -> bool {
    // Preserve the existing filename-only meaning for bare patterns.
    if !pattern.as_str().contains('/') {
        return relative
            .file_name()
            .is_some_and(|name| pattern.matches_path(Path::new(name)));
    }
    let text = relative.to_string_lossy().replace('\\', "/");
    let options = glob::MatchOptions {
        case_sensitive: true,
        require_literal_separator: true,
        require_literal_leading_dot: false,
    };
    pattern.matches_with(&text, options)
        || (!pattern.as_str().contains('/')
            && relative
                .file_name()
                .is_some_and(|name| pattern.matches_with(&name.to_string_lossy(), options)))
        || relative
            .ancestors()
            .skip(1)
            .filter(|p| !p.as_os_str().is_empty())
            .any(|parent| {
                let parent = parent.to_string_lossy().replace('\\', "/");
                pattern.matches_with(&parent, options)
                    || pattern.matches_with(&format!("{parent}/"), options)
            })
}

struct FileMatch {
    scope_index: usize,
    relative: String,
    results: Vec<SearchResult>,
    file_entry: Option<MatchFile>,
}

/// `bases` are the requested search directories (none nested in another); each
/// file's output path and exclusion globs are relative to the one containing it.
pub(crate) fn run(
    tools: SagTools,
    bases: Vec<PathBuf>,
    request: MatchRequest,
) -> Result<MatchOutput> {
    let matcher = Arc::new(Matcher::new(&request)?);
    let filters: Arc<Vec<(bool, glob::Pattern)>> = Arc::new(
        request
            .options
            .filters
            .iter()
            .map(|filter| {
                Ok((
                    filter.include,
                    glob::Pattern::new(&filter.pattern.replace('\\', "/"))
                        .context("文件过滤通配符无效")?,
                ))
            })
            .collect::<Result<Vec<_>>>()?,
    );
    let mode = request.options.output;
    if mode == MatchOutputMode::OnlyMatching && request.options.invert_match {
        bail!("-o 不能与 -v 同时使用")
    }
    if mode != MatchOutputMode::Lines
        && (request.options.before_context > 0 || request.options.after_context > 0)
    {
        bail!("上下文参数只能用于匹配行输出")
    }
    let walk_paths: Vec<PathBuf> = tools.scope.iter().map(PathBuf::from).collect();
    let scopes = bases
        .iter()
        .map(|base| store::path_text(base))
        .collect::<Result<Vec<_>>>()?;
    let mut output = MatchOutput {
        protocol_version: VERSION,
        scope: scopes.first().context("缺少搜索目录")?.clone(),
        scopes,
        results: vec![],
        files: vec![],
        matched: false,
        truncated: false,
    };
    let budget = MatchBudget {
        used: Mutex::new(serde_json::to_vec(&output)?.len()),
        truncated: AtomicBool::new(false),
    };

    let excluded_dirs: Arc<Vec<PathBuf>> = Arc::new(
        tools
            .store
            .excluded_directories()?
            .into_iter()
            .map(PathBuf::from)
            .collect(),
    );
    let all_roots = tools.store.roots()?;
    let active_roots: Arc<Vec<PathBuf>> = Arc::new(
        all_roots
            .iter()
            .filter(|root| {
                bases.iter().any(|path| {
                    path.starts_with(&root.path) || Path::new(&root.path).starts_with(path)
                })
            })
            .map(|root| PathBuf::from(&root.path))
            .collect(),
    );
    let conversions: Arc<HashMap<PathBuf, PathBuf>> = Arc::new(tools.store.valid_conversion_map()?);
    let bases = Arc::new(bases);
    let request = Arc::new(request);
    let settings = Arc::new(tools.settings.clone());
    let cancel = tools.cancel.clone();

    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get().clamp(1, 12))
        .min(settings.runtime.query_workers.max(1));

    let matched_any = Arc::new(AtomicBool::new(false));
    let stop_early = Arc::new(AtomicBool::new(false));
    let total_selected = Arc::new(AtomicUsize::new(0));
    let collected: Arc<Mutex<Vec<FileMatch>>> = Arc::new(Mutex::new(Vec::new()));
    let walk_error: Arc<Mutex<Option<anyhow::Error>>> = Arc::new(Mutex::new(None));

    for walk_root in walk_paths {
        if cancel.is_cancelled() {
            bail!("已停止");
        }
        if stop_early.load(Ordering::Relaxed) || budget.truncated.load(Ordering::Relaxed) {
            break;
        }
        let source = tools.store.conversion_source(&walk_root)?;
        let project = all_roots
            .iter()
            .find(|project| {
                source
                    .as_ref()
                    .unwrap_or(&walk_root)
                    .starts_with(&project.path)
            })
            .context("目录已从知识库移除")?;
        let project_root = PathBuf::from(&project.path);
        let private = tools.store.attachment_subtrees(&project_root);
        if private.iter().any(|path| walk_root.starts_with(path)) { continue; }

        // Let ignore load every ancestor rule in its own directory. Prune all
        // siblings outside the requested subtree before descending into them.
        let mut builder = crate::ignore_rules::builder(&project_root);
        builder.hidden(false).follow_links(false).threads(threads);

        let canonical_root = walk_root.canonicalize()?;
        let selected_root = walk_root.clone();
        let excl_filter = excluded_dirs.clone();
        let show_hidden = settings.show_hidden;
        let excluded_names = settings.excluded.clone();
        builder.filter_entry(move |entry| {
            if !entry.path().starts_with(&walk_root) && !walk_root.starts_with(entry.path()) {
                return false;
            }
            if excl_filter.iter().chain(&private).any(|p| entry.path().starts_with(p)) {
                return false;
            }
            if entry.depth() > 0 {
                let ft = entry.file_type();
                if ft.is_some_and(|t| t.is_symlink()) {
                    return false;
                }
                if !show_hidden && entry.file_name().to_string_lossy().starts_with('.') {
                    return false;
                }
                if ft.is_some_and(|t| t.is_dir())
                    && excluded_names
                        .iter()
                        .any(|name| entry.file_name() == name.as_str())
                {
                    return false;
                }
            }
            true
        });

        let walker = builder.build_parallel();
        walker.run(|| {
            let budget = &budget;
            let matcher = matcher.clone();
            let filters = filters.clone();
            let conversions = conversions.clone();
            let bases = bases.clone();
            let active_roots = active_roots.clone();
            let request = request.clone();
            let settings = settings.clone();
            let cancel = cancel.clone();
            let matched_any = matched_any.clone();
            let stop_early = stop_early.clone();
            let total_selected = total_selected.clone();
            let collected = collected.clone();
            let walk_error = walk_error.clone();
            let store = tools.store.clone();
            let selected_root = &selected_root;
            let canonical_root = &canonical_root;
            let mut local_rules: HashMap<PathBuf, crate::folder_index::Rules> = HashMap::new();

            Box::new(move |entry_res| {
                if cancel.is_cancelled() {
                    return WalkState::Quit;
                }
                if stop_early.load(Ordering::Relaxed) || budget.truncated.load(Ordering::Relaxed) {
                    return WalkState::Quit;
                }
                let entry = match entry_res {
                    Ok(entry) => entry,
                    Err(err) => {
                        let mut slot = walk_error.lock().unwrap();
                        if slot.is_none() {
                            *slot = Some(anyhow::anyhow!("无法读取目录或忽略规则：{err}"));
                        }
                        return WalkState::Quit;
                    }
                };
                if let Some(error) = entry.error() {
                    *walk_error.lock().unwrap() =
                        Some(anyhow::anyhow!("无法读取忽略规则：{error}"));
                    return WalkState::Quit;
                }
                if entry.file_type().is_some_and(|t| t.is_symlink()) {
                    return WalkState::Continue;
                }
                if !entry.file_type().is_some_and(|t| t.is_file()) {
                    return WalkState::Continue;
                }
                let file = entry.path();
                let Some((scope_index, base)) =
                    bases.iter().enumerate().find(|(_, b)| file.starts_with(b))
                else {
                    return WalkState::Continue;
                };
                let Some(root_path) = active_roots.iter().find(|r| file.starts_with(r)) else {
                    return WalkState::Continue;
                };
                let rules = match local_rules.entry(root_path.clone()) {
                    std::collections::hash_map::Entry::Occupied(o) => o.into_mut(),
                    std::collections::hash_map::Entry::Vacant(v) => {
                        match crate::folder_index::Rules::new(root_path, &settings) {
                            Ok(r) => v.insert(r),
                            Err(err) => {
                                let mut slot = walk_error.lock().unwrap();
                                if slot.is_none() {
                                    *slot = Some(err);
                                }
                                return WalkState::Quit;
                            }
                        }
                    }
                };
                let options = match rules.file(file) {
                    Ok(opts) => opts,
                    Err(err) => {
                        let mut slot = walk_error.lock().unwrap();
                        if slot.is_none() {
                            *slot = Some(err);
                        }
                        return WalkState::Quit;
                    }
                };

                let is_source = crate::docling::is_source(file);
                let read_path: &Path = if is_source {
                    if !crate::conversion::should_convert(file, options, &settings) {
                        return WalkState::Continue;
                    }
                    let Some(output_path) = conversions.get(file) else {
                        return WalkState::Continue;
                    };
                    output_path.as_path()
                } else if crate::docling::in_output(file) && (!crate::docling::in_output(base) || store.authorize(file).is_err()) {
                    return WalkState::Continue;
                } else if !store::Store::indexable_path(file, options, &settings) {
                    return WalkState::Continue;
                } else {
                    file
                };

                // Apply --include / --exclude filters before reading the file.
                let mut included = filters.first().is_none_or(|(include, _)| !include);
                let rel_for_filter = file.strip_prefix(base).unwrap_or(file);
                for (include, pattern) in filters.iter() {
                    let matches = if *include {
                        file.file_name()
                            .is_some_and(|n| pattern.matches_path(Path::new(n)))
                    } else {
                        path_filter_matches(pattern, rel_for_filter)
                    };
                    if matches {
                        included = *include;
                    }
                }
                if !included {
                    return WalkState::Continue;
                }

                // Resolve converted Markdown before reading it; its valid database
                // mapping is keyed by the source, which can live outside the output tree.
                let fail_read = |error: anyhow::Error| {
                    *walk_error.lock().unwrap() = Some(anyhow::anyhow!("无法匹配 {}：{error:#}", file.display()));
                    WalkState::Quit
                };
                let canonical_source = match file.canonicalize() {
                    Ok(path) => path,
                    Err(error) => return fail_read(error.into()),
                };
                let Ok(relative_source) = file.strip_prefix(selected_root) else {
                    return WalkState::Continue;
                };
                if canonical_source != canonical_root.join(relative_source) {
                    return WalkState::Continue;
                }
                let read_path = if is_source {
                    let Ok(output) = store.indexed_path(read_path) else {
                        return WalkState::Continue;
                    };
                    if output != read_path {
                        return WalkState::Continue;
                    }
                    output
                } else {
                    canonical_source
                };
                let (raw, _permit) = match store.matching_input(&read_path, &settings.runtime, || cancel.is_cancelled()) {
                    Ok(input) => input,
                    Err(error) => return fail_read(error),
                };
                let body = match crate::document_text::read_borrowed(&read_path, &raw) {
                    Ok(text) => text,
                    Err(_) if crate::document_text::looks_binary(&raw) => return WalkState::Continue,
                    Err(error) => return fail_read(error.into()),
                };
                if body.len() > settings.runtime.max_decoded_text_mib * 1024 * 1024 {
                    return fail_read(anyhow::anyhow!("解码后正文超过 {} MiB", settings.runtime.max_decoded_text_mib));
                }
                let relative = format!("./{}", rel_for_filter.to_string_lossy().replace('\\', "/"));
                let Ok(absolute_path) = store::path_text(&read_path) else {
                    return WalkState::Continue;
                };
                // Claim at most one slot per selected line (one per file for -l).
                let claim = || {
                    let Some(limit) = request.max_results else {
                        return true;
                    };
                    match total_selected.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                        (n < limit).then_some(n + 1)
                    }) {
                        Ok(previous) => {
                            if previous + 1 == limit {
                                stop_early.store(true, Ordering::Relaxed);
                            }
                            true
                        }
                        Err(_) => false,
                    }
                };
                let save_file = |count| {
                    let entry = MatchFile {
                        path: relative.clone(),
                        absolute_path: absolute_path.clone(),
                        count: (mode == MatchOutputMode::Count).then_some(count),
                    };
                    if budget.accept(&entry) {
                        collected.lock().unwrap().push(FileMatch {
                            scope_index,
                            relative: relative.clone(),
                            results: vec![],
                            file_entry: Some(entry),
                        });
                    }
                };

                // Whole-file prefilter: skips scanning lines of non-matching files for both -F and -E.
                let might_match = matcher.might_match_file(&body);
                if !might_match && !request.options.invert_match {
                    if mode == MatchOutputMode::Count {
                        save_file(0);
                    }
                    return WalkState::Continue;
                }

                // Fast paths that don't need context or line spans allocation.
                if mode == MatchOutputMode::Quiet {
                    let hit = iter_lines(&body).any(|(s, e)| {
                        matcher.is_match_line(&body[s..e]) != request.options.invert_match
                    });
                    if hit {
                        matched_any.store(true, Ordering::Relaxed);
                        stop_early.store(true, Ordering::Relaxed);
                        return WalkState::Quit;
                    }
                    return WalkState::Continue;
                }

                if mode == MatchOutputMode::Files || mode == MatchOutputMode::Count {
                    let mut count = 0usize;
                    for (s, e) in iter_lines(&body) {
                        if cancel.is_cancelled() || budget.truncated.load(Ordering::Relaxed) {
                            return WalkState::Quit;
                        }
                        if matcher.is_match_line(&body[s..e]) == request.options.invert_match {
                            continue;
                        }
                        if !claim() {
                            break;
                        }
                        matched_any.store(true, Ordering::Relaxed);
                        count += 1;
                        if mode == MatchOutputMode::Files || stop_early.load(Ordering::Relaxed) {
                            break;
                        }
                    }
                    if mode == MatchOutputMode::Count || count > 0 {
                        save_file(count);
                    }
                    return WalkState::Continue;
                }

                let mut file_results = vec![];
                let mut emit = |start, end, content: Option<&str>, matched_lines| {
                    if content.is_some_and(|text| !budget.fits_content(text)) {
                        return false;
                    }
                    let result = SearchResult {
                        heading: String::new(),
                        path: relative.clone(),
                        absolute_path: absolute_path.clone(),
                        start_line: start,
                        end_line: end,
                        content: content.map(str::to_owned),
                        matched_lines,
                    };
                    if !budget.accept(&result) {
                        return false;
                    }
                    file_results.push(result);
                    true
                };
                let context =
                    request.options.before_context > 0 || request.options.after_context > 0;
                // Each edge of a context window advances independently in one
                // direction. A hit late in a file needs no table of all line offsets.
                let mut starts = iter_lines(&body).enumerate().peekable();
                let mut ends = iter_lines(&body).enumerate().peekable();
                let mut last = (0, 0);
                let mut group: Option<ContextGroup> = None;
                'lines: for (index, (s, e)) in iter_lines(&body).enumerate() {
                    if cancel.is_cancelled() || budget.truncated.load(Ordering::Relaxed) {
                        break;
                    }
                    let line = &body[s..e];
                    if matcher.is_match_line(line) == request.options.invert_match {
                        continue;
                    }
                    if !claim() {
                        break;
                    }
                    matched_any.store(true, Ordering::Relaxed);
                    if mode == MatchOutputMode::OnlyMatching {
                        let mut from = 0;
                        while let Some(found) = matcher.find(line, from) {
                            if cancel.is_cancelled() {
                                break 'lines;
                            }
                            if !found.is_empty()
                                && !emit(index + 1, index + 1, Some(&line[found.clone()]), vec![])
                            {
                                break 'lines;
                            }
                            if found.end > from {
                                from = found.end;
                            } else if found.end < line.len() {
                                from = found.end
                                    + line[found.end..].chars().next().unwrap().len_utf8();
                            } else {
                                break;
                            }
                        }
                    } else if context {
                        let first = index.saturating_sub(request.options.before_context);
                        let through = index.saturating_add(request.options.after_context);
                        while starts.peek().is_some_and(|(line, _)| *line < first) { starts.next(); }
                        let first_byte = starts.peek().expect("context starts before the match").1.0;
                        while ends.peek().is_some_and(|(line, _)| *line <= through) {
                            let (line, (_, byte)) = ends.next().unwrap();
                            last = (line, byte);
                        }
                        if group.as_ref().is_some_and(|g| first > g.last + 1) {
                            let g = group.take().unwrap();
                            if !emit(g.first + 1, g.last + 1, request.content.then(|| &body[g.bytes]), g.matched) {
                                break;
                            }
                        }
                        let g = group.get_or_insert_with(|| ContextGroup {
                            first, last: last.0, bytes: first_byte..last.1, matched: vec![],
                        });
                        g.last = last.0;
                        g.bytes.end = last.1;
                        if g.matched.len() >= MAX_RESPONSE as usize / 2 {
                            budget.truncated.store(true, Ordering::Relaxed);
                            break;
                        }
                        g.matched.push(index + 1);
                    } else if !emit(
                        index + 1,
                        index + 1,
                        request.content.then_some(line),
                        vec![],
                    ) {
                        break;
                    }
                    if stop_early.load(Ordering::Relaxed) {
                        break;
                    }
                }
                if let Some(g) = group {
                    emit(g.first + 1, g.last + 1, request.content.then(|| &body[g.bytes]), g.matched);
                }
                if !file_results.is_empty() {
                    collected.lock().unwrap().push(FileMatch {
                        scope_index,
                        relative,
                        results: file_results,
                        file_entry: None,
                    });
                }
                WalkState::Continue
            })
        });
    }

    if cancel.is_cancelled() {
        bail!("已停止");
    }
    if let Some(err) = walk_error.lock().unwrap().take() {
        return Err(err);
    }

    output.matched = matched_any.load(Ordering::Relaxed);
    output.truncated = budget.truncated.load(Ordering::Relaxed);
    if mode == MatchOutputMode::Quiet {
        return Ok(output);
    }

    let mut file_matches = Arc::try_unwrap(collected)
        .ok()
        .expect("all parallel walkers finished")
        .into_inner()
        .unwrap();
    // Deterministic ordering by (scope_index, relative path).
    file_matches.sort_by(|a, b| {
        a.scope_index
            .cmp(&b.scope_index)
            .then_with(|| a.relative.cmp(&b.relative))
    });

    for item in file_matches {
        if let Some(entry) = item.file_entry {
            output.files.push(entry);
        }
        output.results.extend(item.results);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collection_stops_when_the_last_result_fills_the_budget() {
        let entry = MatchFile {
            path: "./guide".into(),
            absolute_path: "/docs/guide".into(),
            count: Some(1),
        };
        let entry_size = serde_json::to_vec(&entry).unwrap().len() + 1;
        let budget = MatchBudget {
            used: Mutex::new(MAX_RESPONSE as usize - 1024 - entry_size),
            truncated: AtomicBool::new(false),
        };
        assert!(budget.accept(&entry));
        assert!(!budget.accept(&entry));
        assert!(budget.truncated.load(Ordering::Relaxed));
    }
}
