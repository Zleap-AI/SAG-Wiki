pub use sag_protocol::{Term,Trace};
use crate::{
    store::{ScopedStatistics, SearchScope, Store},
    text::{quote, search_terms, tokenize},
    types::{Candidate, Retrieval},
};
use anyhow::{bail, Result};
use fancy_regex::Regex;
use icu_collator::{Collator, CollatorOptions};
use icu_locid::locale;
use indexmap::IndexMap;
use std::{
    collections::{HashMap, HashSet},
    future::Future,
    sync::LazyLock,
};
use tokio_util::sync::CancellationToken;

static NAMES: LazyLock<Regex> = LazyLock::new(|| {
    let word = r"(?:\p{Lu}\.|\p{Lu}[\p{L}\p{M}]*(?:[-’']\p{Lu}[\p{L}\p{M}]*)*)";
    Regex::new(&format!(
        r"(?<![\p{{L}}\p{{N}}]){word}(?:[ \t]+{word})+(?![\p{{L}}\p{{N}}])"
    ))
    .unwrap()
});
static SENTENCES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?<!\b[A-Z])[.!?]\s+|[。！？]+\s*|\n+").unwrap());

pub fn name_phrases(s: &str) -> Result<Vec<(usize, usize, String)>> {
    NAMES
        .find_iter(s)
        .map(|r| {
            let m = r?;
            Ok((m.start(), m.end(), tokenize(m.as_str()).join(" ")))
        })
        .collect()
}
fn sentences(text: &str) -> Result<Vec<&str>> {
    let mut out = vec![];
    let mut end = 0;
    for m in SENTENCES.find_iter(text) {
        let m = m?;
        out.push(&text[end..m.start()]);
        end = m.end()
    }
    out.push(&text[end..]);
    Ok(out)
}
pub fn expansion_terms(
    store: &Store,
    query: &str,
    seeds: &[Candidate],
    limit: usize,
) -> Result<Vec<Term>> {
    expansion_terms_in_scope(store, query, seeds, limit, None, &CancellationToken::new())
}

fn expansion_terms_in_scope(
    store: &Store,
    query: &str,
    seeds: &[Candidate],
    limit: usize,
    statistics: Option<&ScopedStatistics>,
    cancel: &CancellationToken,
) -> Result<Vec<Term>> {
    let query_words = tokenize(query);
    let query_set: HashSet<_> = query_words.iter().cloned().collect();
    let max_score = seeds.iter().map(|s| s.score).fold(0., f64::max);
    let mut passages = vec![];
    let mut vocabulary: HashSet<String> = query_set.clone();
    for seed in seeds {
        let mut parts = vec![];
        for sentence in sentences(&seed.content)? {
            let names = name_phrases(sentence)?;
            let mut ungrouped = String::new();
            let mut end = 0;
            for (start, stop, _) in &names {
                ungrouped.push_str(&sentence[end..*start]);
                ungrouped.push(' ');
                end = *stop;
            }
            ungrouped.push_str(&sentence[end..]);
            let mut words = tokenize(&ungrouped);
            words.extend(names.iter().map(|(_, _, term)| term.clone()));
            vocabulary.extend(words.iter().cloned());
            parts.push((sentence.to_owned(), words, names));
        }
        passages.push((seed, parts));
    }
    let vocabulary: Vec<_> = vocabulary.into_iter().collect();
    let (total, counts) = match statistics {
        Some(stats) => (stats.chunks as f64, stats.frequencies(store, &vocabulary, true, cancel)?),
        None => (store.chunk_count()? as f64, store.frequencies(&vocabulary)?),
    };
    let frequencies: HashMap<_, _> = counts.into_iter()
        .map(|(term, count)| (term, count as f64)).collect();
    let idf = |term: &str| {
        let df = frequencies[term];
        (1. + (total - df + 0.5) / (df + 0.5)).ln()
    };
    let mut ranked: HashMap<String, Term> = HashMap::new();
    for (seed, parts) in passages {
        let weight = 0.5
            + 0.5
                * if max_score > 0. {
                    seed.score / max_score
                } else {
                    0.
                };
        let mut counts: IndexMap<String, usize> = IndexMap::new();
        let mut contexts: HashMap<String, f64> = HashMap::new();
        let mut name_terms = HashSet::new();
        for (sentence, words, names) in &parts {
            let mut unique = HashSet::new();
            let mut context = 0.;
            for word in tokenize(sentence) {
                if unique.insert(word.clone()) && query_set.contains(&word) {
                    context += idf(&word)
                }
            }
            for word in words {
                *counts.entry(word.clone()).or_default() += 1;
                let old = contexts.entry(word.clone()).or_default();
                *old = old.max(context);
            }
            name_terms.extend(names.iter().map(|(_, _, term)| term.clone()));
        }
        for (term, tf) in counts {
            if tokenize(&term).iter().all(|w| query_set.contains(w)) || frequencies[&term] == 0. {
                continue;
            }
            let score = (1. + (tf as f64).ln()) * idf(&term) * (1. + contexts[&term]) * weight;
            if !ranked.contains_key(&term) || score > ranked[&term].score {
                ranked.insert(
                    term.clone(),
                    Term {
                        kind: if name_terms.contains(&term) {
                            "name_phrase"
                        } else {
                            "word"
                        }
                        .into(),
                        term,
                        score,
                    },
                );
            }
        }
    }
    let collator = Collator::try_new(&locale!("en").into(), CollatorOptions::new())
        .map_err(|e| anyhow::anyhow!("词项排序初始化失败：{e:?}"))?;
    let mut terms: Vec<Term> = ranked.into_values().collect();
    terms.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| collator.compare(&a.term, &b.term))
    });
    terms.truncate(limit);
    Ok(terms)
}
pub fn interleave(lists: Vec<Vec<Candidate>>, limit: usize) -> Vec<Candidate> {
    let mut seen = HashSet::new();
    let mut result = vec![];
    for rank in 0..limit {
        for list in &lists {
            if let Some(c) = list.get(rank) {
                if seen.insert(c.id) {
                    let mut c = c.clone();
                    c.order = result.len();
                    result.push(c);
                    if result.len() == limit {
                        return result;
                    }
                }
            }
        }
    }
    result
}

fn select_deep_passages(query: &str, terms: &[String], candidates: &mut Vec<Candidate>) {
    const LIMIT: usize = 50;
    if candidates.len() <= LIMIT {
        return;
    }
    // Expansion interleaves term lists. The tree needs BM25 order for rank and
    // score gaps, but Jev and its evidence must keep the original retrieval order.
    candidates.sort_unstable_by(|a, b| a.bm25.total_cmp(&b.bm25).then(a.id.cmp(&b.id)));
    let keep: HashSet<_> = crate::quick_rank::order(query, terms, candidates)
        .into_iter()
        .take(LIMIT)
        .map(|i| candidates[i].id)
        .collect();
    candidates.retain(|c| keep.contains(&c.id));
    candidates.sort_unstable_by_key(|c| c.order);
}

fn rank(mut candidates: Vec<Candidate>) -> Vec<Candidate> {
    candidates.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then(a.order.cmp(&b.order))
            .then(a.id.cmp(&b.id))
    });
    candidates
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetrievalProgress {
    pub stage: &'static str,
    pub count: usize,
    pub round: Option<usize>,
    pub total_rounds: Option<usize>,
}

#[derive(Default)]
struct SearchTrackerState {
    round: Option<usize>,
    total_rounds: Option<usize>,
    pool_size: usize,
}

pub struct SearchProgressTracker {
    started: std::time::Instant,
    state: std::sync::Mutex<SearchTrackerState>,
}

impl SearchProgressTracker {
    pub fn new(total_rounds: usize) -> Self {
        Self {
            started: std::time::Instant::now(),
            state: std::sync::Mutex::new(SearchTrackerState {
                round: None,
                total_rounds: Some(total_rounds),
                pool_size: 0,
            }),
        }
    }

    pub fn retrieval(
        &self,
        update: RetrievalProgress,
    ) -> (&'static str, usize, crate::types::SearchProgress) {
        let mut state = self.state.lock().unwrap();
        state.round = update.round;
        if update.total_rounds.is_some() {
            state.total_rounds = update.total_rounds;
        }
        if update.stage == "Jev 正在判断相关原文" {
            state.pool_size = update.count;
        }
        let progress = crate::types::SearchProgress {
            round: state.round,
            total_rounds: state.total_rounds,
            completed: None,
            total: None,
            elapsed_ms: Some(self.started.elapsed().as_millis() as u64),
            heartbeat: false,
            detail: None,
        };
        (update.stage, update.count, progress)
    }

    pub fn score(
        &self,
        update: crate::models::ScoreProgress,
    ) -> (&'static str, usize, crate::types::SearchProgress) {
        let state = self.state.lock().unwrap();
        let progress = crate::types::SearchProgress {
            round: state.round,
            total_rounds: state.total_rounds,
            completed: Some(update.completed_batches),
            total: Some(update.total_batches),
            elapsed_ms: Some(self.started.elapsed().as_millis() as u64),
            heartbeat: update.heartbeat,
            detail: update.detail,
        };
        ("Jev 正在判断相关原文", state.pool_size, progress)
    }
}

#[derive(serde::Serialize)]
pub struct SearchOutput {
    pub results: Vec<Candidate>,
    pub trace: Vec<Trace>,
}
pub async fn search<F, Fut>(
    store: &Store,
    query: &str,
    scope: &[String],
    options: &Retrieval,
    cancel: &CancellationToken,
    score: F,
    progress: impl Fn(&str, usize),
) -> Result<SearchOutput>
where
    F: FnMut(Vec<Candidate>, Vec<Candidate>) -> Fut,
    Fut: Future<Output = Result<Vec<Candidate>>>,
{
    search_with_details(store, query, scope, options, cancel, score, |update| {
        progress(update.stage, update.count);
    })
    .await
}
pub async fn search_with_details<F, Fut>(
    store: &Store,
    query: &str,
    scope: &[String],
    options: &Retrieval,
    cancel: &CancellationToken,
    score: F,
    progress: impl Fn(RetrievalProgress),
) -> Result<SearchOutput>
where
    F: FnMut(Vec<Candidate>, Vec<Candidate>) -> Fut,
    Fut: Future<Output = Result<Vec<Candidate>>>,
{
    retrieve_in_scope_with_details(store, query, SearchScope::Paths(scope), &[], options,
        ResultMode::Files, cancel, score, progress).await
}
pub async fn retrieve<F, Fut>(
    store: &Store,
    query: &str,
    scope: &[String],
    references: &[String],
    options: &Retrieval,
    cancel: &CancellationToken,
    score: F,
    progress: impl Fn(&str, usize),
) -> Result<SearchOutput>
where
    F: FnMut(Vec<Candidate>, Vec<Candidate>) -> Fut,
    Fut: Future<Output = Result<Vec<Candidate>>>,
{
    retrieve_in_scope(store, query, SearchScope::Paths(scope), references, options, cancel, score, progress).await
}
pub(crate) async fn retrieve_in_scope<F, Fut>(
    store: &Store,
    query: &str,
    scope: SearchScope<'_>,
    references: &[String],
    options: &Retrieval,
    cancel: &CancellationToken,
    score: F,
    progress: impl Fn(&str, usize),
) -> Result<SearchOutput>
where
    F: FnMut(Vec<Candidate>, Vec<Candidate>) -> Fut,
    Fut: Future<Output = Result<Vec<Candidate>>>,
{
    retrieve_in_scope_with_details(store, query, scope, references, options, ResultMode::Passages, cancel, score, |update| {
        progress(update.stage, update.count);
    })
    .await
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ResultMode {
    Files,
    Passages,
}

pub(crate) async fn retrieve_in_scope_with_details<F, Fut>(
    store: &Store,
    query: &str,
    scope: SearchScope<'_>,
    references: &[String],
    options: &Retrieval,
    mode: ResultMode,
    cancel: &CancellationToken,
    score: F,
    progress: impl Fn(RetrievalProgress),
) -> Result<SearchOutput>
where
    F: FnMut(Vec<Candidate>, Vec<Candidate>) -> Fut,
    Fut: Future<Output = Result<Vec<Candidate>>>,
{
    let mut options = options.clone();
    let file_limit = if mode == ResultMode::Files {
        options.candidate_k = 100;
        Some(100)
    } else {
        None
    };
    retrieve_inner(store, query, scope, references, &options, cancel, file_limit, score, progress).await
}
async fn retrieve_inner<F, Fut>(
    store: &Store,
    query: &str,
    scope: SearchScope<'_>,
    references: &[String],
    options: &Retrieval,
    cancel: &CancellationToken,
    file_limit: Option<usize>,
    mut score: F,
    progress: impl Fn(RetrievalProgress),
) -> Result<SearchOutput>
where
    F: FnMut(Vec<Candidate>, Vec<Candidate>) -> Fut,
    Fut: Future<Output = Result<Vec<Candidate>>>,
{
    let version = store.version()?;
    if options.max_hops > 2 { bail!("SAG2 V10 最多扩展两轮") }
    if cancel.is_cancelled() { bail!("已停止") }
    let total_rounds = options.max_hops + 1;
    progress(RetrievalProgress {
        stage: "正在加载搜索索引",
        count: 0,
        round: None,
        total_rounds: Some(total_rounds),
    });
    if cancel.is_cancelled() { bail!("已停止") }
    let corpus = store.retrieval_titles_in_scope(scope, references, cancel)?;
    let repaired = corpus.repair(query, |term| store.has_candidate_match_in_scope(&quote(term), scope, references, &[]))?;
    let query_terms = search_terms(&repaired);
    let expression = query_terms.iter().map(|t| quote(t)).collect::<Vec<_>>().join(" OR ");
    if expression.is_empty() && references.is_empty() {
        return Ok(SearchOutput {
            results: vec![],
            trace: vec![],
        });
    };
    let expression = if expression.is_empty() {
        String::from("\"\"")
    } else {
        expression
    };
    let statistics = match scope {
        SearchScope::Help(_) => None,
        _ => store.scoped_statistics(version, scope, references, cancel)?,
    };
    let mut retained: Vec<Candidate> = vec![];
    let mut frontier = vec![];
    let mut expanded = HashSet::new();
    let mut seen = HashSet::new();
    let mut carried = IndexMap::new();
    let mut protected = IndexMap::new();
    let mut trace = vec![];
    let mut latest = IndexMap::<i64, Candidate>::new();
    for hop in 0..=options.max_hops {
        if cancel.is_cancelled() {
            bail!("已停止")
        };
        if store.version()? != version {
            bail!("索引已更新，请重新查询")
        };
        if hop > 0 && frontier.is_empty() {
            break;
        }
        let mut terms = if hop > 0 {
            expansion_terms_in_scope(store, query, &frontier, options.expansion_term_limit, statistics.as_deref(), cancel)?
        } else {
            vec![]
        };
        if hop > 0 && terms.is_empty() {
            break;
        };
        progress(RetrievalProgress {
            stage: if hop == 0 {
                "正在检索原文"
            } else {
                "正在扩展检索"
            },
            count: hop,
            round: Some(hop + 1),
            total_rounds: Some(total_rounds),
        });
        let excluded: Vec<i64> = seen.iter().copied().collect();
        corpus.resolve_terms_in_scope(store, &mut terms, scope, references, &excluded)?;
        // FTS5 assigns phrase indices in expression order, including duplicates.
        let scoped_rank = statistics.as_ref().map(|stats| {
            let phrases = terms.iter().map(|t| t.term.clone()).chain(query_terms.iter().cloned()).collect::<Vec<_>>();
            stats.rank(store, &phrases, cancel)
        }).transpose()?;
        let candidates = if hop == 0 {
            let mut hits = store.candidate_query_with_rank(
                &expression,
                None,
                scope,
                references,
                &excluded,
                options.candidate_k,
                scoped_rank.as_ref(),
            )?;
            if file_limit.is_some() {
                select_deep_passages(query, &query_terms, &mut hits);
            }
            for c in hits.iter().take(5) {
                protected.insert(c.id, c.clone());
            }
            if references.is_empty() {
                hits
            } else {
                let mut combined = IndexMap::new();
                for c in store.reference_candidates(references, options.candidate_k)? {
                    if !scope.files_only() || scope.contains(std::path::Path::new(&c.path)) {
                        combined.insert(c.id, c);
                    }
                }
                for c in hits {
                    combined.insert(c.id, c);
                }
                combined
                    .into_values()
                    .take(options.candidate_k)
                    .enumerate()
                    .map(|(i, mut c)| {
                        c.order = i;
                        c
                    })
                    .collect()
            }
        } else {
            let ranking = format!(
                "{} OR ({expression})",
                terms
                    .iter()
                    .map(|t| quote(&t.term))
                    .collect::<Vec<_>>()
                    .join(" OR ")
            );
            let required = terms.iter().map(|term| quote(&term.term)).collect::<Vec<_>>();
            let lists = store.candidate_queries_in_scope(
                &ranking,
                &required,
                scope,
                references,
                &excluded,
                options.candidate_k,
                scoped_rank.as_ref(),
            )?;
            let mut hits = interleave(lists, options.candidate_k);
            if file_limit.is_some() {
                select_deep_passages(query, &query_terms, &mut hits);
            }
            hits
        };
        if candidates.is_empty() {
            break;
        };
        for c in &frontier {
            carried.insert(c.id, c.clone());
        }
        let mut pool = IndexMap::new();
        if hop > 0 {
            pool.extend(protected.iter().map(|(id, c)| (*id, c.clone())));
            pool.extend(carried.iter().map(|(id, c)| (*id, c.clone())));
        }
        pool.extend(candidates.iter().map(|c| (c.id, c.clone())));
        let mut evidence = if hop > 0 {
            let mut e = carried.clone();
            e.extend(
                candidates
                    .iter()
                    .take(options.seed_k)
                    .map(|c| (c.id, c.clone())),
            );
            e.into_values().collect()
        } else {
            vec![]
        };
        if hop == 2 {
            let count = pool.len();
            let mut history: IndexMap<i64, Candidate> = pool.iter().filter(|(id,_)| latest.contains_key(*id)).map(|(id,c)| (*id,c.clone())).collect();
            let incoming: Vec<_> = pool.values().filter(|c| !latest.contains_key(&c.id)).take(20).cloned().collect();
            let mut previous: Vec<_> = latest.values().cloned().collect();
            previous.sort_by(|a,b| b.score.total_cmp(&a.score).then(a.id.cmp(&b.id)));
            history.extend(previous.into_iter().map(|c| (c.id,c)));
            pool = history.into_iter().take(count-incoming.len()).chain(incoming.into_iter().map(|c| (c.id,c))).collect();
            evidence = retained.iter().take(10).cloned().map(|mut c| {c.previous_score=Some(c.score);c}).collect();
        }
        trace.push(Trace {
            hop,
            candidates: candidates.iter().map(|c| c.id).collect(),
            terms,
            evidence: evidence.iter().map(|c: &Candidate| c.id).collect(),
        });
        progress(RetrievalProgress {
            stage: "Jev 正在判断相关原文",
            count: pool.len(),
            round: Some(hop + 1),
            total_rounds: Some(total_rounds),
        });
        retained = rank(score(pool.into_values().collect(), evidence).await?);
        latest.extend(retained.iter().map(|c| (c.id,c.clone())));
        if cancel.is_cancelled() {
            bail!("已停止")
        };
        if store.version()? != version {
            bail!("索引已更新，请重新查询")
        };
        seen.extend(retained.iter().map(|c| c.id));
        if hop == 0 {
            if let Some(threshold) = options.early_exit_score.filter(|t| (0.0..=1.0).contains(t)) {
                let target = options.top_k.min(options.candidate_k);
                if target > 0
                    && retained.len() >= target
                    && retained.iter().take(target).all(|c| c.score >= threshold)
                {
                    break;
                }
            }
        }
        frontier = retained
            .iter()
            .filter(|c| !expanded.contains(&c.id))
            .take(options.seed_k)
            .cloned()
            .collect();
        expanded.extend(frontier.iter().map(|c| c.id));
    }
    if let Some(limit) = file_limit {
        // The deep-search list also retains already scored matches after the V10 result.
        // This keeps file browsing coverage without another model request.
        let current: HashSet<_> = retained.iter().map(|c| c.id).collect();
        retained.extend(rank(latest.into_values().filter(|c| !current.contains(&c.id)).collect()));
        let mut files = HashSet::new();
        retained.retain(|candidate| {
            files.contains(&candidate.path)
                || (files.len() < limit && files.insert(candidate.path.clone()))
        });
    } else {
        retained.truncate(options.top_k.min(options.candidate_k));
    }
    Ok(SearchOutput {
        results: retained,
        trace,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn c(id: i64) -> Candidate {
        Candidate {
            source_path: None,
            previous_score: None,
            table_row: false,
            id,
            document_id: id,
            path: String::new(),
            title: String::new(),
            heading: String::new(),
            content: String::new(),
            start_line: 1,
            end_line: 1,
            source_ranges: vec![(1, 1)],
            source_spans: vec![],
            figures: vec![],
            bm25: 0.,
            score: 0.,
            order: 0,
            hash: String::new(),
        }
    }
    #[test]
    fn sentence_boundaries_preserve_english_initials_and_split_chinese() {
        assert_eq!(
            sentences("台风登陆。救援开始！人员安全吗？仍在核查").unwrap(),
            vec!["台风登陆", "救援开始", "人员安全吗", "仍在核查"]
        );
        assert_eq!(
            sentences("J. R. Smith arrived. Help! Why?\nNext").unwrap(),
            vec!["J. R. Smith arrived", "Help", "Why", "Next"]
        );
    }
    #[test]
    fn chinese_sentences_do_not_share_expansion_context() {
        for punctuation in ["。", "！", "？"] {
            let dir = tempfile::tempdir().unwrap();
            let files = dir.path().join("files");
            std::fs::create_dir(&files).unwrap();
            let content = [
                "台风登陆福建，救援人员前往沿海",
                "成都大运会开幕",
                "母婴设施建设启动",
            ].join(punctuation);
            std::fs::write(files.join("news.txt"), &content).unwrap();
            let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
            let root = store.add_root(&files).unwrap();
            store.scan(&root, |_| {}).unwrap();
            let mut seed = c(1);
            seed.content = content;
            seed.score = 1.;
            let terms = expansion_terms(&store, "台风 福建", &[seed], 100).unwrap();
            let rescue = terms.iter().find(|t| t.term == "救援").unwrap();
            for word in ["大运会", "母婴"] {
                let unrelated = terms.iter().find(|t| t.term == word).unwrap();
                assert!(rescue.score > unrelated.score, "{punctuation}: {word}");
            }
        }
    }
    #[test]
    fn interleaves_rank_then_term_and_deduplicates() {
        let result = interleave(vec![vec![c(1), c(3), c(4)], vec![c(2), c(3), c(5)]], 5);
        assert_eq!(
            result.iter().map(|c| c.id).collect::<Vec<_>>(),
            vec![1, 2, 3, 4, 5]
        );
    }
    #[test]
    fn names_keep_initials_and_boundaries() {
        let names =
            name_phrases("J. R. Smith met Mary-Jane Watson. A city called New York").unwrap();
        assert_eq!(names.len(), 3);
        assert!(names[0].2.contains("smith"));
    }
    #[tokio::test]
    async fn deep_search_details_track_rounds_and_score_heartbeats() {
        let dir = tempfile::tempdir().unwrap();
        let files = dir.path().join("files");
        std::fs::create_dir(&files).unwrap();
        std::fs::write(files.join("match.txt"), "nebula evidence.").unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let root = store.add_root(&files).unwrap();
        store.scan(&root, |_| {}).unwrap();
        let options = Retrieval { max_hops: 1, ..Default::default() };
        let tracker = SearchProgressTracker::new(options.max_hops + 1);
        let emitted = std::sync::Mutex::new(Vec::new());
        search_with_details(
            &store,
            "nebula",
            &[],
            &options,
            &CancellationToken::new(),
            |mut candidates, _| {
                let (stage, count, progress) = tracker.score(crate::models::ScoreProgress {
                    completed_batches: 0,
                    total_batches: 2,
                    heartbeat: true,
                    detail: None,
                });
                emitted.lock().unwrap().push((stage, count, progress));
                async move {
                    for candidate in &mut candidates {
                        candidate.score = 0.9;
                    }
                    Ok(candidates)
                }
            },
            |update| {
                emitted.lock().unwrap().push(tracker.retrieval(update));
            },
        )
        .await
        .unwrap();
        let emitted = emitted.into_inner().unwrap();
        assert!(emitted.iter().any(|(stage, _, progress)| {
            *stage == "正在加载搜索索引" && progress.round.is_none() && progress.total_rounds == Some(2)
        }));
        assert!(emitted.iter().any(|(stage, _, progress)| {
            *stage == "正在检索原文" && progress.round == Some(1) && progress.total_rounds == Some(2)
        }));
        assert!(emitted.iter().any(|(stage, count, progress)| {
            *stage == "Jev 正在判断相关原文"
                && *count == 1
                && progress.heartbeat
                && progress.round == Some(1)
                && progress.total_rounds == Some(2)
                && progress.completed == Some(0)
                && progress.total == Some(2)
        }));
    }
    #[tokio::test]
    async fn deep_search_reuses_preparation_and_refreshes_after_index_changes() {
        let dir = tempfile::tempdir().unwrap();
        let files = dir.path().join("files");
        std::fs::create_dir(&files).unwrap();
        let matched = files.join("match.txt");
        let unrelated = files.join("unrelated.txt");
        std::fs::write(&matched, "nebula evidence.").unwrap();
        std::fs::write(&unrelated, "unrelated material.").unwrap();
        let database = dir.path().join("index.sqlite");
        let store = Store::open(&database).unwrap();
        let root = store.add_root(&files).unwrap();
        store.scan(&root, |_| {}).unwrap();
        let options = Retrieval { max_hops: 0, ..Default::default() };
        let cancel = CancellationToken::new();
        async fn score(mut candidates: Vec<Candidate>, _: Vec<Candidate>) -> Result<Vec<Candidate>> {
            for candidate in &mut candidates { candidate.score = 0.9; }
            Ok(candidates)
        }
        let first = search(&store, "nebula", &[], &options, &cancel, score, |_, _| {}).await.unwrap();
        // Statistics saved by indexing survive an application restart.
        drop(store);
        let store = Store::open(&database).unwrap();
        // An unchanged index must reuse statistics without reopening unrelated files.
        std::fs::remove_file(&unrelated).unwrap();
        let repeated = search(&store, "nebula", &[], &options, &cancel, score, |_, _| {}).await.unwrap();
        assert_eq!(serde_json::to_value(&first.results).unwrap(), serde_json::to_value(&repeated.results).unwrap());
        // A passage whose source changed since indexing is dropped, not reported as an error.
        std::fs::write(&matched, "changed evidence.").unwrap();
        let stale = search(&store, "nebula", &[], &options, &cancel, score, |_, _| {}).await.unwrap();
        assert!(stale.results.iter().all(|c| c.path != matched.to_str().unwrap()));
        // Another process updating the index must invalidate cached statistics.
        std::fs::write(&matched, "comet replacement evidence.").unwrap();
        let writer = Store::open(&database).unwrap();
        writer.scan(&root, |_| {}).unwrap();
        let updated = search(&store, "comet", &[], &options, &cancel, score, |_, _| {}).await.unwrap();
        assert_eq!(updated.results.len(), 1);
        assert_eq!(updated.results[0].content, "comet replacement evidence.");
    }

    #[tokio::test]
    async fn deep_search_reports_preparation_before_reading_and_checks_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let cancel = CancellationToken::new();
        let stages = std::cell::RefCell::new(Vec::new());
        let output = search(&store, "nebula", &[], &Retrieval::default(), &cancel,
            |_, _| async { panic!("a cancelled search must not score passages") },
            |stage, _| { stages.borrow_mut().push(stage.to_owned()); cancel.cancel(); }).await;
        assert_eq!(stages.borrow().first().map(String::as_str), Some("正在加载搜索索引"));
        assert_eq!(output.err().unwrap().to_string(), "已停止");
    }

    #[test]
    fn deep_selection_uses_section_headings_and_preserves_interleaved_order() {
        let mut hits: Vec<_> = (0..100).rev().enumerate().map(|(order, id)| {
            let mut hit = c(id);
            hit.order = order;
            hit.bm25 = -1.;
            hit.title = "document.md".into();
            hit.content = "text ".repeat(10) + "知识库备份 more contents";
            hit
        }).collect();
        let terms = ["知识库".to_owned(), "备份".to_owned()];
        let mut plain = hits.clone();
        select_deep_passages("知识库备份", &terms, &mut plain);
        assert_eq!(plain.iter().map(|c| c.id).collect::<Vec<_>>(), (0..50).rev().collect::<Vec<_>>());
        hits[49].heading = "入门 / 示例 / 知识库备份".into();
        select_deep_passages("知识库备份", &terms, &mut hits);
        assert_eq!(hits.len(), 50);
        assert_eq!(hits[0].id, 50);
        assert_eq!(hits[0].heading, "入门 / 示例 / 知识库备份");
        assert!(hits.windows(2).all(|pair| pair[0].order < pair[1].order));
    }

    #[tokio::test]
    async fn deep_search_returns_one_hundred_ranked_files_without_changing_answer_limits() {
        let dir = tempfile::tempdir().unwrap();
        let files = dir.path().join("files");
        std::fs::create_dir(&files).unwrap();
        for id in 0..120 {
            std::fs::write(files.join(format!("file-{id:03}.txt")), format!("nebula bridgeword evidence {id}")).unwrap();
        }
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let root = store.add_root(&files).unwrap();
        store.scan(&root, |_| {}).unwrap();
        let options = Retrieval::default();
        async fn score(mut candidates: Vec<Candidate>, _: Vec<Candidate>) -> Result<Vec<Candidate>> {
            for candidate in &mut candidates {
                let id: usize = candidate.title.trim_start_matches("file-").trim_end_matches(".txt").parse().unwrap();
                candidate.score = (120 - id) as f64 / 120.;
            }
            Ok(candidates)
        }
        let output = search(&store, "nebula", &[], &options, &CancellationToken::new(), score, |_, _| {}).await.unwrap();
        assert_eq!(output.results.len(), 100);
        assert_eq!(output.results.iter().map(|c| c.path.as_str()).collect::<HashSet<_>>().len(), 100);
        assert_eq!(output.results.iter().map(|c| c.id).collect::<HashSet<_>>().len(), 100);
        assert_eq!(output.results.first().unwrap().title, "file-000.txt");
        assert_eq!(output.trace.iter().map(|t| t.candidates.len()).collect::<Vec<_>>(), [50, 50]);
        let options = Retrieval { candidate_k: 80, ..options };
        let answer = retrieve(&store, "nebula", &[], &[], &options, &CancellationToken::new(), score, |_, _| {}).await.unwrap();
        assert_eq!(answer.trace[0].candidates.len(), 80);
        assert_eq!(answer.results.len(), 10);
    }
    #[tokio::test]
    async fn deep_search_keeps_multiple_matches_per_file_beyond_one_hundred_passages() {
        let dir = tempfile::tempdir().unwrap();
        let files = dir.path().join("files");
        std::fs::create_dir(&files).unwrap();
        for id in 0..60 {
            let paragraph = format!("nebula bridgeword chapter{id}. ").repeat(60);
            std::fs::write(files.join(format!("file-{id}.txt")), [&paragraph, &paragraph, &paragraph].into_iter().cloned().collect::<Vec<_>>().join("\n\n")).unwrap();
        }
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let root = store.add_root(&files).unwrap();
        store.scan(&root, |_| {}).unwrap();
        let options = Retrieval { max_hops: 2, ..Retrieval::default() };
        let output = search(&store, "nebula", &[], &options, &CancellationToken::new(), |mut candidates, _| async move {
            for candidate in &mut candidates { candidate.score = 0.8; }
            Ok(candidates)
        }, |_, _| {}).await.unwrap();
        assert_eq!(output.trace.iter().map(|t| t.candidates.len()).collect::<Vec<_>>(), [50, 50, 50]);
        assert!(output.results.len() > 100);
        assert!(output.results.iter().map(|c| &c.path).collect::<HashSet<_>>().len() < 100);
        assert_eq!(output.results.iter().map(|c| c.id).collect::<HashSet<_>>().len(), output.results.len());
    }
    #[tokio::test]
    async fn deep_search_statistics_match_the_selected_library() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let a = dir.path().join("selected");
        let b = dir.path().join("other");
        std::fs::create_dir(&a)?;
        std::fs::create_dir(&b)?;
        for (file, body) in [
            ("seed", "nebula alpha beta"),
            ("one", "alpha"),
            ("two", "beta"),
            ("three", "beta"),
        ] {
            std::fs::write(a.join(format!("{file}.txt")), body)?;
        }
        let store = Store::open(&dir.path().join("index.sqlite"))?;
        let selected = store.add_root(&a)?;
        store.scan(&selected, |_| {})?;
        let scope = [selected.clone()];
        let files = store.files()?.into_iter().map(|file| file.path).collect::<Vec<_>>();
        async fn run(store: &Store, scope: SearchScope<'_>, query: &str) -> Result<SearchOutput> {
            let options = Retrieval { expansion_term_limit: 1, ..Default::default() };
            retrieve_in_scope(store, query, scope, &[], &options, &CancellationToken::new(),
                |mut candidates, _| async move {
                    for c in &mut candidates { c.score = 0.8; }
                    Ok(candidates)
                }, |_, _| {}).await
        }
        let baseline = run(&store, SearchScope::Paths(&scope), "nebula").await?;
        assert_eq!(baseline.trace[1].terms[0].term, "alpha");
        let ranked = run(&store, SearchScope::Paths(&scope), "alpha beta").await?;
        let outside = store.add_root(&b)?;
        for i in 0..20 {
            std::fs::write(b.join(format!("{i}.txt")), "alpha alpha alpha outside")?;
        }
        store.scan(&outside, |_| {})?;
        // Warm the whole-library statistics and the fast search cache first.
        let global = run(&store, SearchScope::Paths(&[]), "nebula").await?;
        assert_eq!(global.trace[1].terms[0].term, "beta");
        let query = crate::text::match_query("alpha beta");
        let fast = store.candidate_query(&query, None, &scope, &[], &[], 50)?;
        assert_ne!(fast[0].id, ranked.trace[0].candidates[0]);
        // Help filters candidates by language while retaining global BM25 and expansion.
        let help = run(&store, SearchScope::Help(&scope), "nebula").await?;
        assert_eq!(help.trace[1].terms[0].term, "beta");
        let help = run(&store, SearchScope::Help(&scope), "alpha beta").await?;
        assert_eq!(help.trace[0].candidates, fast.iter().map(|c| c.id).collect::<Vec<_>>());
        for selection in [SearchScope::Paths(&scope), SearchScope::Files(&files)] {
            let actual = run(&store, selection, "nebula").await?;
            assert_eq!(serde_json::to_value(actual.trace)?, serde_json::to_value(&baseline.trace)?);
            let actual = run(&store, selection, "alpha beta").await?;
            assert_eq!(actual.trace[0].candidates, ranked.trace[0].candidates);
            for (hit, expected) in actual.results.iter().zip(&ranked.results) {
                assert_eq!(hit.id, expected.id);
                assert!((hit.bm25 - expected.bm25).abs() < 1e-12);
            }
        }
        assert_eq!(store.candidate_query(&query, None, &scope, &[], &[], 50)?[0].id, fast[0].id);
        assert!(run(&store, SearchScope::Files(&[]), "nebula").await?.results.is_empty());
        std::fs::write(a.join("new.txt"), "alpha")?;
        std::fs::write(a.join("more.txt"), "alpha")?;
        store.scan(&selected, |_| {})?;
        assert_eq!(run(&store, SearchScope::Paths(&scope), "nebula").await?.trace[1].terms[0].term, "beta");
        Ok(())
    }

    #[tokio::test]
    async fn all_hops_keep_scope() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        std::fs::write(a.join("a.md"), "bridge beta alpha").unwrap();
        std::fs::write(b.join("b.md"), "bridge gamma beta").unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        let root = store.add_root(dir.path()).unwrap();
        store.scan(&root, |_| {}).unwrap();
        let output = retrieve(
            &store,
            "bridge",
            &[a.to_str().unwrap().into()],
            &[],
            &Retrieval::default(),
            &CancellationToken::new(),
            |mut candidates, evidence| async move {
                assert!(evidence.iter().all(|c| c.path.contains("/a/")));
                for c in &mut candidates {
                    c.score = 0.8;
                }
                Ok(candidates)
            },
            |_, _| {},
        )
        .await
        .unwrap();
        assert!(output
            .results
            .iter()
            .all(|c| Path::new(&c.path).starts_with(&a)));
    }
    use std::path::Path;
}

#[cfg(test)]
mod oracle_tests {
    use super::*;
    use rusqlite::params;
    use serde_json::{json, Value};
    fn fixture() -> Value {
        serde_json::from_str(include_str!("../../tests/sag2_v10_oracle.json")).unwrap()
    }
    #[test]
    fn tokenizer_matches_frozen_v10() {
        for row in fixture()["tokenizer"].as_array().unwrap() {
            assert_eq!(
                json!(tokenize(row["text"].as_str().unwrap())),
                row["tokens"],
                "{}",
                row["text"]
            );
        }
    }
    #[tokio::test]
    async fn frozen_v10_requests_and_rounds() {
        let fixture = fixture();
        for case in fixture["cases"].as_array().unwrap() {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::open(&dir.path().join("oracle.sqlite")).unwrap();
            {
                let db = store.connection();
                for (i, doc) in fixture["corpus"].as_array().unwrap().iter().enumerate() {
                    let id = i as i64 + 1;
                    let title = doc["title"].as_str().unwrap();
                    let content = doc["text"].as_str().unwrap();
                    let path = dir.path().join(format!("{id}.txt"));
                    std::fs::write(&path, content).unwrap();
                    db.execute(
                        "INSERT INTO documents(id,root,path,name,hash,mtime) VALUES(?,?,?,?,?,?)",
                        params![
                            id,
                            "/fixture",
                            path.to_str().unwrap(),
                            title,
                            crate::store::hash(content.as_bytes()),
                            0,
                        ],
                    )
                    .unwrap();
                    db.execute(
                        "INSERT INTO chunks(id,document_id,heading,ranges,start_line,end_line) VALUES(?,?,?,?,?,?)",
                        params![id, id, "", json!([[1, 1]]).to_string(), 1, 1],
                    )
                    .unwrap();
                    db.execute(
                        "INSERT INTO chunk_fts(rowid,title,heading,body) VALUES(?,?,?,?)",
                        params![
                            id,
                            crate::text::index_text(title),
                            "",
                            crate::text::index_text(content)
                        ],
                    )
                    .unwrap();
                }
            }
            let options: Retrieval = serde_json::from_value(case["options"].clone()).unwrap();
            let mut round = 0usize;
            let expected = case["requests"].as_array().unwrap();
            let query = case["query"].as_str().unwrap();
            let output = retrieve(
                &store,
                query,
                &[],
                &[],
                &options,
                &CancellationToken::new(),
                |candidates, evidence| {
                    let actual = crate::models::jev_batches(
                        query,
                        candidates.clone(),
                        &evidence,
                        "jev-latest",
                    )
                    .unwrap();
                    assert_eq!(
                        actual[0].0, expected[round],
                        "request round {round}, {query}"
                    );
                    round += 1;
                    async move {
                        let titles: Vec<_> = evidence.iter().map(|c| c.title.as_str()).collect();
                        Ok(candidates
                            .into_iter()
                            .map(|mut c| {
                                c.score = match c.title.as_str() {
                                    "Anchor" => 0.8,
                                    "Multiple" => {
                                        if titles.contains(&"Anchor") {
                                            0.95
                                        } else {
                                            0.1
                                        }
                                    }
                                    "Bridge" => {
                                        if titles.contains(&"Multiple") {
                                            0.99
                                        } else {
                                            0.05
                                        }
                                    }
                                    "High" => 0.7,
                                    "Series" => 0.08,
                                    _ => 0.01,
                                };
                                c
                            })
                            .collect())
                    }
                },
                |_, _| {},
            )
            .await
            .unwrap();
            assert_eq!(round, expected.len());
            // Keep the frozen scores and candidate set, but return relevance order.
            let expected_scores: HashMap<i64, f64> = case["result"]["ranked_ids"]
                .as_array().unwrap().iter()
                .zip(case["result"]["ranked_scores"].as_array().unwrap())
                .map(|(id, score)| (id.as_i64().unwrap(), score.as_f64().unwrap()))
                .collect();
            assert_eq!(output.results.len(), expected_scores.len());
            for candidate in &output.results {
                assert_eq!(candidate.score, expected_scores[&candidate.id]);
            }
            assert!(output.results.windows(2).all(|pair| pair[0].score >= pair[1].score));
            for (actual, want) in output
                .trace
                .iter()
                .zip(case["result"]["rounds"].as_array().unwrap())
            {
                assert_eq!(json!(actual.candidates), want["ids"]);
                assert_eq!(
                    json!(actual.terms.iter().map(|t| &t.term).collect::<Vec<_>>()),
                    want["terms"]
                );
            }
        }
    }

    #[tokio::test]
    async fn calibrated_hop0_early_exit_skips_further_hops() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("docs");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("a.md"), "# Auth\n\nAlpha token validates session permissions and references bridgeword.\n").unwrap();
        std::fs::write(root.join("b.md"), "# Bridge\n\nBridgeword links to extra secondary context.\n").unwrap();
        let store = Store::open(&dir.path().join("test.sqlite")).unwrap();
        let key = store.add_root(&root).unwrap();
        store.scan(&key, |_| {}).unwrap();

        let options = Retrieval {
            max_hops: 2,
            top_k: 1,
            early_exit_score: Some(0.9),
            ..Default::default()
        };
        let mut calls = 0usize;
        let output = retrieve(
            &store,
            "Alpha token",
            &[key],
            &[],
            &options,
            &CancellationToken::new(),
            |mut candidates, _| {
                calls += 1;
                async move {
                    for c in &mut candidates {
                        c.score = 0.95;
                    }
                    Ok(candidates)
                }
            },
            |_, _| {},
        )
        .await
        .unwrap();
        assert_eq!(calls, 1, "expected Hop-0 early exit to skip Hops 1-2");
        assert_eq!(output.trace.len(), 1);
        assert_eq!(output.results.len(), 1);
    }
}
