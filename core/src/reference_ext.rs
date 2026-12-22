use anyhow::{anyhow, Result};
use sag_protocol::reference::{ReaderPage, Reference, SearchQuery, SyncConfig};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub fn csl_styles_catalog() -> Vec<(&'static str, &'static str)> {
    vec![
        ("apa", "APA (author-date)"),
        ("numeric", "IEEE (numeric)"),
        ("mla", "MLA (author-date)"),
        ("chicago", "Chicago (author-date)"),
        ("gb7714", "GB/T 7714"),
    ]
}

fn flip_name(n: &str) -> String {
    let mut parts: Vec<&str> = n.split(", ").collect();
    parts.reverse();
    parts.join(" ")
}

fn authors_joined(r: &Reference) -> Vec<String> {
    r.authors.iter().map(|a| crate::reference::normalize_author(a)).collect()
}

fn csl_mla(r: &Reference) -> String {
    let authors = authors_joined(r);
    let names = match authors.len() {
        0 => String::new(),
        1 => authors[0].clone(),
        _ => format!("{}, and {}", authors[0], authors[1..].iter().map(|a| flip_name(a)).collect::<Vec<_>>().join(", ")),
    };
    let mut out = String::new();
    if !names.is_empty() {
        out.push_str(&format!("{names}. "));
    }
    out.push_str(&format!("\"{}.\"", r.title.trim()));
    if !r.venue.trim().is_empty() {
        out.push_str(&format!(" {}", r.venue.trim()));
        if !r.volume.trim().is_empty() {
            out.push_str(&format!(", vol. {}", r.volume.trim()));
        }
        if !r.issue.trim().is_empty() {
            out.push_str(&format!(", no. {}", r.issue.trim()));
        }
    }
    if let Some(y) = r.year {
        out.push_str(&format!(", {y}"));
    }
    if !r.pages.trim().is_empty() {
        out.push_str(&format!(", pp. {}", r.pages.trim()));
    }
    out.push('.');
    out
}

fn csl_chicago(r: &Reference) -> String {
    let authors = authors_joined(r);
    let names = match authors.len() {
        0 => String::new(),
        1 => authors[0].clone(),
        _ => format!("{}, and {}", authors[0], authors[1..].iter().map(|a| flip_name(a)).collect::<Vec<_>>().join(", ")),
    };
    let mut out = String::new();
    if !names.is_empty() {
        out.push_str(&format!("{names}. "));
    }
    out.push_str(&format!("\"{}.\"", r.title.trim()));
    if !r.venue.trim().is_empty() {
        out.push_str(&format!(" {}", r.venue.trim()));
        if !r.volume.trim().is_empty() {
            out.push_str(&format!(" {}", r.volume.trim()));
        }
        if !r.issue.trim().is_empty() {
            out.push_str(&format!(", no. {}", r.issue.trim()));
        }
    }
    if let Some(y) = r.year {
        out.push_str(&format!(" ({y})"));
    }
    if !r.pages.trim().is_empty() {
        out.push_str(&format!(": {}", r.pages.trim()));
    }
    out.push('.');
    if !r.doi.trim().is_empty() {
        out.push_str(&format!(" https://doi.org/{}", r.doi.trim()));
    }
    out
}

fn csl_gb7714(index: usize, r: &Reference) -> String {
    let authors: Vec<String> = r
        .authors
        .iter()
        .map(|a| {
            let n = crate::reference::normalize_author(a);
            match n.split_once(", ") {
                Some((family, given)) => {
                    let initials: String = given.split_whitespace().filter_map(|p| p.chars().next()).map(|c| c.to_ascii_uppercase()).collect();
                    format!("{} {}", family.to_uppercase(), initials)
                }
                None => n.to_uppercase(),
            }
        })
        .collect();
    let mut out = format!("[{index}] ");
    if !authors.is_empty() {
        out.push_str(&format!("{}. ", authors.join(", ")));
    }
    out.push_str(&format!("{}[J]", r.title.trim()));
    if !r.venue.trim().is_empty() {
        out.push_str(&format!(". {}", r.venue.trim()));
    }
    if let Some(y) = r.year {
        out.push_str(&format!(", {y}"));
    }
    if !r.volume.trim().is_empty() {
        out.push_str(&format!(", {}", r.volume.trim()));
        if !r.issue.trim().is_empty() {
            out.push_str(&format!("({})", r.issue.trim()));
        }
    }
    if !r.pages.trim().is_empty() {
        out.push_str(&format!(": {}", r.pages.trim()));
    }
    out.push('.');
    out
}

pub fn render_csl_style(items: &[Reference], style: &str) -> Vec<String> {
    match style.to_ascii_lowercase().as_str() {
        "mla" => items.iter().map(csl_mla).collect(),
        "chicago" => items.iter().map(csl_chicago).collect(),
        "gb7714" => items.iter().enumerate().map(|(i, r)| csl_gb7714(i + 1, r)).collect(),
        other => crate::reference::render_csl(items, other),
    }
}

pub fn to_bibtex(items: &[Reference]) -> String {
    let mut out = String::new();
    for (i, r) in items.iter().enumerate() {
        let family = r.authors.first().and_then(|a| crate::reference::normalize_author(a).split(',').next().map(str::to_string)).unwrap_or_default();
        let base: String = format!("{}{}", family, r.year.map(|y| y.to_string()).unwrap_or_default()).chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
        let key = if base.is_empty() { format!("ref{}", i + 1) } else { base };
        let entry = if r.kind == "book" { "book" } else { "article" };
        out.push_str(&format!("@{entry}{{{key},\n"));
        for (name, value) in [("title", r.title.clone()), ("author", r.authors.join(" and ")), ("journal", r.venue.clone()), ("year", r.year.map(|y| y.to_string()).unwrap_or_default()), ("volume", r.volume.clone()), ("number", r.issue.clone()), ("pages", r.pages.clone()), ("publisher", r.publisher.clone()), ("isbn", r.isbn.clone()), ("doi", r.doi.clone()), ("url", r.url.clone())] {
            if !value.trim().is_empty() {
                out.push_str(&format!("  {name} = {{{}}},\n", value.trim().replace(['{', '}'], "")));
            }
        }
        out.push_str("}\n\n");
    }
    out
}

fn xml_unescape(text: &str) -> String {
    text.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'")
}

fn xml_field(block: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    match (block.find(&open), block.find(&close)) {
        (Some(i), Some(j)) if j > i => xml_unescape(block[i + open.len()..j].trim()),
        _ => String::new(),
    }
}

/// EndNote XML 导入（最小解析：record/ref-type/titles/contributors/dates）。
pub fn parse_endnote_xml(text: &str) -> Vec<Reference> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("<record>") {
        let after = &rest[start + 8..];
        let Some(end) = after.find("</record>") else { break };
        let block = &after[..end];
        let title = xml_field(block, "title");
        if title.is_empty() {
            rest = &after[end..];
            continue;
        }
        let kind = if block.contains("name=\"Book\"") {
            "book"
        } else if block.contains("name=\"Book Section\"") {
            "incollection"
        } else if block.contains("name=\"Conference Paper\"") {
            "inproceedings"
        } else if block.contains("name=\"Thesis\"") {
            "thesis"
        } else {
            "article"
        };
        let authors: Vec<String> = {
            let mut list = Vec::new();
            let mut inner = block;
            while let Some(i) = inner.find("<author>") {
                let tail = &inner[i + 8..];
                let Some(j) = tail.find("</author>") else { break };
                let name = xml_unescape(tail[..j].trim());
                if !name.is_empty() {
                    list.push(name);
                }
                inner = &tail[j + 9..];
            }
            list
        };
        let year = xml_field(block, "year").parse::<i32>().ok();
        let venue = {
            let s = xml_field(block, "secondary-title");
            if s.is_empty() { xml_field(block, "alt-title") } else { s }
        };
        out.push(Reference {
            kind: kind.into(),
            title,
            authors,
            year,
            venue,
            doi: xml_field(block, "electronic-resource-num"),
            pages: xml_field(block, "pages"),
            publisher: xml_field(block, "publisher"),
            ..Default::default()
        });
        rest = &after[end + 9..];
    }
    out
}

/// Zotero JSON（itemType/creators/date/publicationTitle/DOI/tags）导入。
pub fn parse_zotero_json(text: &str) -> Vec<Reference> {
    let list: Vec<serde_json::Value> = serde_json::from_str(text).unwrap_or_default();
    let mut out = Vec::new();
    for v in list {
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        let title = s("title");
        if title.is_empty() {
            continue;
        }
        let kind = match s("itemType").as_str() {
            "journalArticle" => "article",
            "book" => "book",
            "bookSection" => "incollection",
            "conferencePaper" => "inproceedings",
            "thesis" => "thesis",
            "report" => "report",
            _ => "misc",
        };
        let authors: Vec<String> = v
            .get("creators")
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|c| {
                        let last = c.get("lastName").and_then(|x| x.as_str()).unwrap_or("");
                        let first = c.get("firstName").and_then(|x| x.as_str()).unwrap_or("");
                        let name = if !last.is_empty() { if first.is_empty() { last.to_string() } else { format!("{first} {last}") } } else { c.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string() };
                        if name.trim().is_empty() { None } else { Some(name) }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let year = s("date").get(..4).and_then(|y| y.parse::<i32>().ok());
        let tags: Vec<String> = v
            .get("tags")
            .and_then(|x| x.as_array())
            .map(|arr| arr.iter().filter_map(|t| t.get("tag").and_then(|x| x.as_str()).map(str::to_string)).collect())
            .unwrap_or_default();
        out.push(Reference {
            kind: kind.into(),
            title,
            authors,
            year,
            venue: {
                let p = s("publicationTitle");
                if p.is_empty() { s("bookTitle") } else { p }
            },
            doi: s("DOI"),
            isbn: s("ISBN"),
            volume: s("volume"),
            issue: s("issue"),
            pages: s("pages"),
            publisher: s("publisher"),
            url: s("url"),
            summary: s("abstractNote"),
            tags,
            ..Default::default()
        });
    }
    out
}

pub fn normalize_title(title: &str) -> String {
    title.to_lowercase().chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn title_similarity(a: &str, b: &str) -> f64 {
    let na = normalize_title(a);
    let nb = normalize_title(b);
    let wa: HashSet<&str> = na.split_whitespace().collect();
    let wb: HashSet<&str> = nb.split_whitespace().collect();
    if wa.is_empty() || wb.is_empty() {
        return 0.0;
    }
    let inter = wa.intersection(&wb).count() as f64;
    let union = wa.union(&wb).count() as f64;
    inter / union
}

/// 查重分组：DOI 精确、标题规范化精确、或标题相似度 >=0.7 且年份/首作者之一一致。
pub fn duplicate_groups(items: &[Reference]) -> Vec<Vec<String>> {
    let n = items.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut Vec<usize>, x: usize) -> usize {
        if p[x] != x {
            let root = find(p, p[x]);
            p[x] = root;
        }
        p[x]
    }
    for i in 0..n {
        for j in (i + 1)..n {
            let a = &items[i];
            let b = &items[j];
            let doi_match = !a.doi.trim().is_empty() && a.doi.trim().eq_ignore_ascii_case(b.doi.trim());
            let title_a = normalize_title(&a.title);
            let title_b = normalize_title(&b.title);
            let title_exact = !title_a.is_empty() && title_a == title_b;
            let author_match = a.authors.first().map(|x| crate::reference::normalize_author(x)) == b.authors.first().map(|x| crate::reference::normalize_author(x));
            let fuzzy = title_similarity(&a.title, &b.title) >= 0.7 && (a.year == b.year || author_match);
            if doi_match || title_exact || fuzzy {
                let ra = find(&mut parent, i);
                let rb = find(&mut parent, j);
                if ra != rb {
                    parent[rb] = ra;
                }
            }
        }
    }
    let mut groups: HashMap<usize, Vec<String>> = HashMap::new();
    for i in 0..n {
        let root = find(&mut parent, i);
        groups.entry(root).or_default().push(items[i].id.clone());
    }
    let mut out: Vec<Vec<String>> = groups.into_values().filter(|g| g.len() > 1).collect();
    out.sort();
    out
}

pub fn matches_query(r: &Reference, q: &SearchQuery, has_attachment: bool) -> bool {
    let lower = |s: &str| s.to_lowercase();
    if !q.text.trim().is_empty() {
        let needle = lower(q.text.trim());
        let hay = [r.title.as_str(), r.summary.as_str(), r.venue.as_str(), r.doi.as_str(), r.url.as_str(), r.extra.as_str(), &r.authors.join(" ")].join(" ").to_lowercase();
        if !hay.contains(&needle) {
            return false;
        }
    }
    if !q.title.trim().is_empty() && !lower(&r.title).contains(&lower(q.title.trim())) {
        return false;
    }
    if !q.author.trim().is_empty() && !r.authors.iter().any(|a| lower(a).contains(&lower(q.author.trim()))) {
        return false;
    }
    if !q.kind.trim().is_empty() && !r.kind.eq_ignore_ascii_case(q.kind.trim()) {
        return false;
    }
    if !q.doi.trim().is_empty() && !r.doi.to_lowercase().contains(&lower(q.doi.trim())) {
        return false;
    }
    if let Some(from) = q.year_from {
        if r.year.unwrap_or(i32::MIN) < from {
            return false;
        }
    }
    if let Some(to) = q.year_to {
        if r.year.unwrap_or(i32::MAX) > to {
            return false;
        }
    }
    if !q.tag.trim().is_empty() && !r.tags.iter().any(|t| crate::reference::normalize_tag(t) == crate::reference::normalize_tag(&q.tag)) {
        return false;
    }
    if !q.collection.trim().is_empty() && !r.collections.iter().any(|c| c == &q.collection || c.starts_with(&format!("{}/", q.collection))) {
        return false;
    }
    if q.has_attachment && !has_attachment {
        return false;
    }
    true
}

/// RSS/Atom 解析为文献条目。
pub fn parse_feed_references(xml: &[u8]) -> Result<Vec<Reference>> {
    let feed = feed_rs::parser::parse(xml).map_err(|e| anyhow!("RSS 解析失败：{e}"))?;
    let mut out = Vec::new();
    for entry in feed.entries {
        let title = entry.title.map(|t| t.content).unwrap_or_default();
        if title.trim().is_empty() {
            continue;
        }
        let url = entry.links.first().map(|l| l.href.clone()).unwrap_or_default();
        let summary = entry.summary.map(|s| s.content).unwrap_or_default();
        let authors: Vec<String> = entry.authors.into_iter().filter(|a| !a.name.trim().is_empty()).map(|a| a.name).collect();
        let year = entry.published.or(entry.updated).and_then(|d| d.to_rfc3339().get(..4).and_then(|y| y.parse::<i32>().ok()));
        out.push(Reference { kind: "article".into(), title, url, summary, authors, year, tags: vec!["RSS".into()], ..Default::default() });
    }
    Ok(out)
}

pub fn split_text_pages(text: &str, max_chars: usize) -> Vec<String> {
    let mut pages = Vec::new();
    let mut current = String::new();
    for block in text.split("\n\n") {
        let block = block.trim();
        if block.is_empty() {
            continue;
        }
        if !current.is_empty() && current.chars().count() + block.chars().count() + 2 > max_chars {
            pages.push(std::mem::take(&mut current));
        }
        if block.chars().count() > max_chars {
            let mut chunk = String::new();
            for ch in block.chars() {
                chunk.push(ch);
                if chunk.chars().count() >= max_chars {
                    pages.push(std::mem::take(&mut chunk));
                }
            }
            if !chunk.is_empty() {
                pages.push(chunk);
            }
            continue;
        }
        if !current.is_empty() {
            current.push_str("\n\n");
        }
        current.push_str(block);
    }
    if !current.is_empty() {
        pages.push(current);
    }
    pages
}

/// 阅读器分页：PDF 按页提取文本，EPUB/其他由 anydoc 转 Markdown 后按块分页。
pub fn reader_pages(path: &Path) -> Result<Vec<ReaderPage>> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "pdf" {
        let bytes = std::fs::read(path)?;
        let extraction = pdf_inspector::extract_pages_markdown_mem(&bytes, None)?;
        return Ok(extraction.pages.into_iter().map(|p| ReaderPage { page: p.page as usize + 1, text: p.markdown }).collect());
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("sag-ref-reader-{stamp}.md"));
    let outcome = crate::anydoc::convert(path, &tmp, || false)?;
    let text = std::fs::read_to_string(&tmp).unwrap_or_default();
    let _ = std::fs::remove_file(&tmp);
    if matches!(outcome, crate::anydoc::Outcome::NeedsOcr(_)) && text.trim().is_empty() {
        if let crate::anydoc::Outcome::NeedsOcr(message) = outcome {
            return Err(anyhow!(message));
        }
    }
    Ok(split_text_pages(&text, 1800).into_iter().enumerate().map(|(i, text)| ReaderPage { page: i + 1, text }).collect())
}

pub fn library_snapshot(items: &[Reference]) -> String {
    serde_json::json!({ "version": 1, "exported_at": crate::store::now(), "items": items }).to_string()
}

pub fn merge_snapshot(local: &mut Vec<Reference>, snapshot: &str) -> Result<usize> {
    let value: serde_json::Value = serde_json::from_str(snapshot).map_err(|e| anyhow!("同步快照无效：{e}"))?;
    let items = value.get("items").cloned().unwrap_or(value);
    let remote: Vec<Reference> = serde_json::from_value(items).map_err(|e| anyhow!("同步快照条目无效：{e}"))?;
    let mut added = 0;
    for r in remote {
        let duplicate = local.iter().any(|l| {
            (!l.id.is_empty() && l.id == r.id)
                || (!l.doi.trim().is_empty() && l.doi.trim().eq_ignore_ascii_case(r.doi.trim()))
                || (!normalize_title(&l.title).is_empty() && normalize_title(&l.title) == normalize_title(&r.title))
        });
        if !duplicate {
            local.push(r);
            added += 1;
        }
    }
    Ok(added)
}

/// WebDAV 快照同步：Some 上传，None 下载。
pub async fn webdav_sync(config: &SyncConfig, snapshot: Option<&str>) -> Result<String> {
    anyhow::ensure!(!config.url.trim().is_empty(), "缺少 WebDAV 地址");
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(30)).build()?;
    let url = format!("{}/sag-wiki-references.json", config.url.trim().trim_end_matches('/'));
    match snapshot {
        Some(text) => {
            let mut req = client.put(&url).body(text.to_string());
            if !config.username.is_empty() {
                req = req.basic_auth(&config.username, Some(&config.password));
            }
            let res = req.send().await?;
            anyhow::ensure!(res.status().is_success(), "WebDAV 上传失败：{}", res.status());
            Ok(String::new())
        }
        None => {
            let mut req = client.get(&url);
            if !config.username.is_empty() {
                req = req.basic_auth(&config.username, Some(&config.password));
            }
            let res = req.send().await?;
            anyhow::ensure!(res.status().is_success(), "WebDAV 下载失败：{}", res.status());
            Ok(res.text().await?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Reference {
        Reference {
            id: "r1".into(),
            kind: "article".into(),
            title: "A Study of Things".into(),
            authors: vec!["Alice Smith".into(), "Bob Jones".into()],
            year: Some(2024),
            venue: "Journal of Tests".into(),
            volume: "12".into(),
            issue: "3".into(),
            pages: "45-67".into(),
            doi: "10.1000/abc".into(),
            tags: vec!["nlp".into()],
            ..Default::default()
        }
    }

    #[test]
    fn csl_styles_and_bibtex_export() {
        let r = sample();
        let mla = render_csl_style(std::slice::from_ref(&r), "mla");
        assert!(mla[0].starts_with("Smith, Alice, and Bob Jones. \"A Study of Things.\" Journal of Tests"));
        let chicago = render_csl_style(std::slice::from_ref(&r), "chicago");
        assert!(chicago[0].contains("(2024): 45-67"));
        let gb = render_csl_style(std::slice::from_ref(&r), "gb7714");
        assert!(gb[0].starts_with("[1] SMITH A, JONES B. A Study of Things[J]"));
        let ids = csl_styles_catalog();
        assert_eq!(ids.len(), 5);
        assert!(ids.iter().any(|(id, _)| *id == "gb7714"));
        let bib = to_bibtex(std::slice::from_ref(&r));
        assert!(bib.starts_with("@article{smith2024,"));
        assert!(bib.contains("author = {Alice Smith and Bob Jones}"));
    }

    #[test]
    fn imports_endnote_zotero_and_biblatex() {
        let xml = r#"<?xml version="1.0"?><xml><records><record><ref-type name="Journal Article">17</ref-type><contributors><authors><author>Alice Smith</author></authors></contributors><titles><title>A Study of Things</title><secondary-title>Journal of Tests</secondary-title></titles><dates><year>2024</year></dates><electronic-resource-num>10.1000/abc</electronic-resource-num><pages>45-67</pages></record></records></xml>"#;
        let endnote = parse_endnote_xml(xml);
        assert_eq!(endnote.len(), 1);
        assert_eq!(endnote[0].title, "A Study of Things");
        assert_eq!(endnote[0].authors, vec!["Alice Smith"]);
        assert_eq!(endnote[0].year, Some(2024));
        assert_eq!(endnote[0].doi, "10.1000/abc");

        let zotero_json = r#"[{"itemType":"journalArticle","title":"A Study of Things","creators":[{"creatorType":"author","firstName":"Alice","lastName":"Smith"}],"date":"2024-05-01","publicationTitle":"Journal of Tests","volume":"12","issue":"3","pages":"45-67","DOI":"10.1000/abc","ISBN":"","publisher":"","url":"https://example.com","abstractNote":"sum","tags":[{"tag":"nlp"}]}]"#;
        let zotero = parse_zotero_json(zotero_json);
        assert_eq!(zotero.len(), 1);
        assert_eq!(zotero[0].kind, "article");
        assert_eq!(zotero[0].authors, vec!["Alice Smith"]);
        assert_eq!(zotero[0].venue, "Journal of Tests");
        assert_eq!(zotero[0].tags, vec!["nlp"]);
        assert_eq!(zotero[0].year, Some(2024));

        let biblatex = "@incollection{key1, title = {Chapter One}, author = {Lee, Carol}, year = {2021}, publisher = {Press}}";
        let parsed = crate::store::parse_bibtex(biblatex);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Chapter One");
    }

    #[test]
    fn dedupes_fuzzy_and_merges_snapshot() {
        let a = sample();
        let mut b = sample();
        b.id = "r2".into();
        b.title = "A Study of Thing".into();
        let other = Reference { id: "r3".into(), title: "Completely Different".into(), ..Default::default() };
        let groups = duplicate_groups(&[a.clone(), b, other]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].len(), 2);
        let snap = library_snapshot(std::slice::from_ref(&a));
        let mut local = vec![a.clone()];
        let added = merge_snapshot(&mut local, &snap).unwrap();
        assert_eq!(added, 0);
        let remote = library_snapshot(&[Reference { id: "r9".into(), title: "Remote Paper".into(), ..Default::default() }]);
        let added = merge_snapshot(&mut local, &remote).unwrap();
        assert_eq!(added, 1);
        assert_eq!(local.len(), 2);
    }

    #[test]
    fn parses_feed_and_splits_reader_pages() {
        let rss = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>Journal</title><item><title>Feed Paper</title><link>https://example.com/p</link><description>Summary</description><author>alice@example.com</author><pubDate>Mon, 01 Jan 2024 00:00:00 GMT</pubDate></item></channel></rss>"#;
        let refs = parse_feed_references(rss.as_bytes()).unwrap();
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].title, "Feed Paper");
        assert_eq!(refs[0].url, "https://example.com/p");
        assert!(refs[0].tags.contains(&"RSS".to_string()));
        let pages = split_text_pages("aaa\n\nbbb\n\nccc", 10);
        assert_eq!(pages, vec!["aaa\n\nbbb".to_string(), "ccc".to_string()]);
    }

    #[test]
    fn matches_advanced_search_fields() {
        let r = sample();
        let base = SearchQuery::default();
        assert!(matches_query(&r, &base, false));
        assert!(matches_query(&r, &SearchQuery { author: "smith".into(), ..Default::default() }, false));
        assert!(!matches_query(&r, &SearchQuery { author: "lee".into(), ..Default::default() }, false));
        assert!(matches_query(&r, &SearchQuery { year_from: Some(2020), year_to: Some(2024), ..Default::default() }, false));
        assert!(!matches_query(&r, &SearchQuery { year_from: Some(2025), ..Default::default() }, false));
        assert!(matches_query(&r, &SearchQuery { tag: "NLP".into(), ..Default::default() }, false));
        assert!(!matches_query(&r, &SearchQuery { has_attachment: true, ..Default::default() }, false));
        assert!(matches_query(&r, &SearchQuery { has_attachment: true, ..Default::default() }, true));
        assert!(matches_query(&r, &SearchQuery { kind: "article".into(), doi: "10.1000".into(), ..Default::default() }, false));
    }
}
