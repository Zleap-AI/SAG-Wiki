use crate::service::Service;
use anyhow::{anyhow, Context, Result};
use regex::Regex;
use sag_protocol::reference::{Action, Reference};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const UA: &str = "SAG-Wiki/1.0 (reference-capture)";

pub async fn dispatch(service: &Service, action: Action) -> Result<serde_json::Value> {
    match action {
        Action::List => Ok(serde_json::to_value(service.store.references()?)?),
        Action::Save { reference } => Ok(serde_json::to_value(service.store.save_reference(&reference)?)?),
        Action::Delete { id } => {
            service.store.delete_reference(&id)?;
            Ok(serde_json::Value::Null)
        }
        Action::ImportBibtex { text } => Ok(serde_json::to_value(service.store.import_bibtex(&text)?)?),
        Action::ImportRis { text } => Ok(serde_json::to_value(service.store.import_ris(&text)?)?),
        Action::ImportCsl { text } => Ok(serde_json::to_value(service.store.import_csl(&text)?)?),
        Action::Capture { input, translate } => {
            let mut reference = capture(service, &input).await?;
            if translate {
                translate_reference(service, &mut reference, None).await?;
            }
            let saved = service.store.save_reference(&reference)?;
            Ok(serde_json::to_value(saved)?)
        }
        Action::Translate { id, lang } => {
            let mut reference = service
                .store
                .references()?
                .into_iter()
                .find(|r| r.id == id)
                .ok_or_else(|| anyhow!("未找到文献：{id}"))?;
            translate_reference(service, &mut reference, lang.as_deref()).await?;
            let saved = service.store.save_reference(&reference)?;
            Ok(serde_json::to_value(saved)?)
        }
    }
}

fn strip_tags(text: &str) -> String {
    let re = Regex::new(r"<[^>]+>").unwrap();
    re.replace_all(text, " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_doi(input: &str) -> Option<String> {
    let re = Regex::new(r#"10\.\d{4,9}/[^\s"<>]+"#).unwrap();
    re.find(input).map(|m| m.as_str().trim_end_matches(['.', ',', ')']).to_string())
}

fn extract_arxiv(input: &str) -> Option<String> {
    let re = Regex::new(r"(?i)(?:arxiv\.org/(?:abs|pdf)/|arxiv:)([0-9]{4}\.[0-9]{4,5}(?:v\d+)?|[a-z-]+/[0-9]{7})").unwrap();
    re.captures(input).map(|c| c[1].to_string())
}

fn http_client(service: &Service) -> Result<reqwest::Client> {
    let settings = service.store.settings()?;
    service.model_http.client(&settings.model_proxy)
}

async fn fetch_text(client: &reqwest::Client, url: &str) -> Result<String> {
    let res = client
        .get(url)
        .header(reqwest::header::USER_AGENT, UA)
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .with_context(|| format!("请求失败：{url}"))?
        .error_for_status()?;
    Ok(res.text().await?)
}

pub async fn capture(service: &Service, input: &str) -> Result<Reference> {
    let input = input.trim();
    if input.is_empty() {
        return Err(anyhow!("请输入 DOI、arXiv 编号或网页链接"));
    }
    let client = http_client(service)?;
    if let Some(doi) = extract_doi(input) {
        return capture_doi(service, &client, &doi).await;
    }
    if let Some(id) = extract_arxiv(input) {
        return capture_arxiv(service, &client, &id).await;
    }
    if input.starts_with("http://") || input.starts_with("https://") {
        return capture_page(service, &client, input).await;
    }
    Err(anyhow!("无法识别输入，请提供 DOI、arXiv 编号或网页链接"))
}

async fn capture_doi(service: &Service, client: &reqwest::Client, doi: &str) -> Result<Reference> {
    let url = format!("https://api.crossref.org/works/{doi}");
    let body = fetch_text(client, &url).await?;
    let root: serde_json::Value = serde_json::from_str(&body)?;
    let m = &root["message"];
    let title = m["title"].as_array().and_then(|a| a.first()).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let authors = m["author"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let given = a["given"].as_str();
                    let family = a["family"].as_str();
                    match (given, family) {
                        (Some(g), Some(f)) => Some(format!("{g} {f}")),
                        (None, Some(f)) => Some(f.to_string()),
                        (Some(g), None) => Some(g.to_string()),
                        _ => None,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let year = m["issued"]["date-parts"][0][0].as_i64().map(|v| v as i32);
    let venue = m["container-title"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .or_else(|| m["publisher"].as_str())
        .unwrap_or("")
        .to_string();
    let summary = strip_tags(m["abstract"].as_str().unwrap_or(""));
    let page_url = m["URL"].as_str().unwrap_or("").to_string();
    let kind = m["type"].as_str().unwrap_or("article").to_string();
    let pdf_url = m["link"]
        .as_array()
        .and_then(|arr| arr.iter().find(|l| l["content-type"].as_str() == Some("application/pdf")))
        .and_then(|l| l["URL"].as_str())
        .map(String::from);
    let mut reference = Reference {
        kind,
        title,
        authors,
        year,
        venue,
        doi: doi.to_string(),
        url: if page_url.is_empty() { format!("https://doi.org/{doi}") } else { page_url },
        summary,
        ..Default::default()
    };
    if let Some(pdf) = pdf_url {
        if let Ok(path) = download_pdf(service, client, &pdf, &reference).await {
            reference.file_path = Some(path);
        }
    }
    Ok(reference)
}

async fn capture_arxiv(service: &Service, client: &reqwest::Client, id: &str) -> Result<Reference> {
    let url = format!("https://export.arxiv.org/api/query?id_list={id}");
    let body = fetch_text(client, &url).await?;
    let entry = body.split("<entry>").nth(1).unwrap_or(&body);
    let pick = |tag: &str| -> String {
        let re = Regex::new(&format!("(?s)<{tag}[^>]*>(.*?)</{tag}>")).unwrap();
        re.captures(entry).map(|c| c[1].split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
    };
    let title = pick("title");
    let summary = pick("summary");
    let authors = Regex::new(r"(?s)<author>.*?<name>(.*?)</name>").unwrap()
        .captures_iter(entry)
        .map(|c| c[1].trim().to_string())
        .collect::<Vec<_>>();
    let year = pick("published").get(..4).and_then(|y| y.parse::<i32>().ok());
    let pdf_url = Regex::new(r#"<link[^>]+title="pdf"[^>]+href="([^"]+)""#).unwrap()
        .captures(entry)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| format!("https://arxiv.org/pdf/{id}"));
    let mut reference = Reference {
        kind: "preprint".into(),
        title,
        authors,
        year,
        venue: "arXiv".into(),
        doi: format!("10.48550/arXiv.{id}"),
        url: format!("https://arxiv.org/abs/{id}"),
        summary,
        ..Default::default()
    };
    if let Ok(path) = download_pdf(service, client, &pdf_url, &reference).await {
        reference.file_path = Some(path);
    }
    Ok(reference)
}

fn meta_tags(html: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let tag_re = Regex::new(r"(?is)<meta\b[^>]*>").unwrap();
    let attr_re = Regex::new(r#"(?is)(name|property|content)\s*=\s*(?:"([^"]*)"|'([^']*)')"#).unwrap();
    for tag in tag_re.find_iter(html) {
        let mut key = String::new();
        let mut content = String::new();
        for cap in attr_re.captures_iter(tag.as_str()) {
            let value = cap.get(2).or(cap.get(3)).map(|m| m.as_str().to_string()).unwrap_or_default();
            match cap[1].to_lowercase().as_str() {
                "name" | "property" => key = value.to_lowercase(),
                "content" => content = value,
                _ => {}
            }
        }
        if !key.is_empty() {
            out.push((key, content.trim().to_string()));
        }
    }
    out
}

async fn capture_page(service: &Service, client: &reqwest::Client, url: &str) -> Result<Reference> {
    let html = fetch_text(client, url).await?;
    let entries = meta_tags(&html);
    let meta = |key: &str| entries.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_default();
    let title = [meta("citation_title"), meta("og:title"), meta("twitter:title")].into_iter().find(|v| !v.is_empty()).unwrap_or_else(|| {
        Regex::new(r"(?is)<title[^>]*>(.*?)</title>").unwrap()
            .captures(&html)
            .map(|c| strip_tags(&c[1]))
            .unwrap_or_default()
    });
    let mut authors: Vec<String> = entries.iter().filter(|(k, _)| k.starts_with("citation_author")).map(|(_, v)| v.clone()).collect();
    if authors.is_empty() {
        authors = meta("author").split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    }
    authors.dedup();
    let year = [meta("citation_publication_date"), meta("citation_date"), meta("article:published_time")]
        .into_iter()
        .find_map(|v| v.get(..4).and_then(|y| y.parse::<i32>().ok()));
    let doi = meta("citation_doi");
    let summary = [meta("description"), meta("og:description"), meta("twitter:description")].into_iter().find(|v| !v.is_empty()).unwrap_or_default();
    let mut reference = Reference {
        kind: meta("citation_journal_title").is_empty().then(|| "webpage".to_string()).unwrap_or_else(|| "article".into()),
        title,
        authors,
        year,
        venue: [meta("citation_journal_title"), meta("citation_conference_title")].into_iter().find(|v| !v.is_empty()).unwrap_or_default(),
        doi: doi.clone(),
        url: meta("citation_public_url").is_empty().then(|| url.to_string()).unwrap_or_else(|| meta("citation_public_url")),
        summary,
        ..Default::default()
    };
    if !doi.is_empty() {
        if let Ok(mut enriched) = capture_doi(service, client, &doi).await {
            if enriched.title.is_empty() { enriched.title = reference.title; }
            if enriched.summary.is_empty() { enriched.summary = reference.summary; }
            if enriched.authors.is_empty() { enriched.authors = reference.authors; }
            enriched.file_path = enriched.file_path.or(reference.file_path);
            return Ok(enriched);
        }
    }
    let pdf_url = meta("citation_pdf_url");
    if !pdf_url.is_empty() {
        if let Ok(path) = download_pdf(service, client, &pdf_url, &reference).await {
            reference.file_path = Some(path);
        }
    }
    Ok(reference)
}

fn pdf_slug(reference: &Reference) -> String {
    let base = if !reference.doi.is_empty() { reference.doi.replace(['/', ' '], "_") } else { reference.title.replace(' ', "_") };
    let cleaned: String = base.chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == '.').take(80).collect();
    if cleaned.is_empty() { "reference".into() } else { cleaned }
}

async fn download_pdf(service: &Service, client: &reqwest::Client, url: &str, reference: &Reference) -> Result<String> {
    let res = client
        .get(url)
        .header(reqwest::header::USER_AGENT, UA)
        .timeout(Duration::from_secs(60))
        .send()
        .await?
        .error_for_status()?;
    let content_type = res.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
    let bytes = res.bytes().await?;
    if bytes.is_empty() || bytes.len() > 50 * 1024 * 1024 {
        return Err(anyhow!("PDF 为空或超过 50MB"));
    }
    if !content_type.contains("pdf") && !bytes.starts_with(b"%PDF") {
        return Err(anyhow!("链接返回的不是 PDF"));
    }
    let dir = service.data_dir.join("references");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.pdf", pdf_slug(reference)));
    std::fs::write(&path, &bytes)?;
    if let Err(e) = ensure_indexed(service, &dir) {
        eprintln!("reference pdf index registration failed: {e:#}");
    }
    Ok(path.to_string_lossy().into_owned())
}

fn ensure_indexed(service: &Service, dir: &std::path::Path) -> Result<()> {
    let roots = service.store.roots()?;
    let target = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    if roots.iter().any(|r| std::path::Path::new(&r.path) == dir || std::path::Path::new(&r.path) == target) {
        return Ok(());
    }
    crate::indexer::add_root(&service.store, &service.scan, dir)?;
    Ok(())
}

fn has_cjk(text: &str) -> bool {
    text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

fn target_lang(reference: &Reference, lang: Option<&str>) -> &'static str {
    match lang {
        Some("en") => "English",
        Some(_) => "Simplified Chinese",
        None => if has_cjk(&reference.title) || has_cjk(&reference.summary) { "English" } else { "Simplified Chinese" },
    }
}

fn chunk_text(text: &str, max_chars: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    for paragraph in text.split("\n\n") {
        if !current.is_empty() && current.chars().count() + paragraph.chars().count() > max_chars {
            chunks.push(std::mem::take(&mut current));
        }
        if paragraph.chars().count() > max_chars {
            let mut piece = String::new();
            for ch in paragraph.chars() {
                piece.push(ch);
                if piece.chars().count() >= max_chars {
                    chunks.push(std::mem::take(&mut piece));
                }
            }
            if !piece.is_empty() {
                chunks.push(piece);
            }
        } else {
            if !current.is_empty() {
                current.push_str("\n\n");
            }
            current.push_str(paragraph);
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    if chunks.is_empty() { chunks.push(text.to_string()); }
    chunks
}

async fn translate_text(service: &Service, text: &str, target: &str) -> Result<String> {
    let settings = service.store.settings()?;
    let config = settings.answer.clone();
    let key = crate::models::secret(&service.data_dir, "answer")?;
    let client = service.model_http.client(&settings.model_proxy)?;
    let messages = vec![
        serde_json::json!({"role":"system","content":format!("You are an academic translation engine. Translate the user's text into {target}. Return only the translation, without notes or quotes.")}),
        serde_json::json!({"role":"user","content":text}),
    ];
    let payload = crate::models::payload(&config, messages, true)?;
    let mut last_error = anyhow!("模型没有返回翻译结果");
    for _ in 0..2 {
        match crate::models::chat_turn(&client, &config, &key, &payload, settings.timeout_secs, &CancellationToken::new(), |_| {}).await {
            Ok(turn) if !turn.text.trim().is_empty() => return Ok(turn.text.trim().to_string()),
            Ok(_) => {}
            Err(e) => last_error = e,
        }
    }
    Err(last_error)
}

async fn translate_reference(service: &Service, reference: &mut Reference, lang: Option<&str>) -> Result<()> {
    let target = target_lang(reference, lang);
    if !reference.title.trim().is_empty() {
        reference.title_translated = Some(translate_text(service, &reference.title, target).await?);
    }
    if !reference.summary.trim().is_empty() {
        let clipped: String = reference.summary.chars().take(20000).collect();
        let mut translated = Vec::new();
        for chunk in chunk_text(&clipped, 2500) {
            translated.push(translate_text(service, &chunk, target).await?);
        }
        reference.summary_translated = Some(translated.join("\n\n"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_doi_from_url_and_text() {
        assert_eq!(extract_doi("https://doi.org/10.1038/nature12373").as_deref(), Some("10.1038/nature12373"));
        assert_eq!(extract_doi("see 10.48550/arXiv.1706.03762.").as_deref(), Some("10.48550/arXiv.1706.03762"));
        assert_eq!(extract_doi("no identifier here"), None);
    }

    #[test]
    fn extracts_arxiv_id_from_urls_and_prefix() {
        assert_eq!(extract_arxiv("https://arxiv.org/abs/1706.03762").as_deref(), Some("1706.03762"));
        assert_eq!(extract_arxiv("arxiv:2412.01234v2").as_deref(), Some("2412.01234v2"));
        assert_eq!(extract_arxiv("https://example.com/paper.pdf"), None);
    }

    #[test]
    fn meta_tags_keep_repeated_authors_and_attribute_order() {
        let html = r#"<meta name="citation_author" content="Alice Smith"><meta content="Bob Jones" name="citation_author"><meta property="og:title" content="Paper"><meta name="citation_doi" content="10.1000/xyz">"#;
        let entries = meta_tags(html);
        let authors: Vec<_> = entries.iter().filter(|(k, _)| k == "citation_author").map(|(_, v)| v.as_str()).collect();
        assert_eq!(authors, vec!["Alice Smith", "Bob Jones"]);
        assert!(entries.contains(&("og:title".to_string(), "Paper".to_string())));
        assert!(entries.contains(&("citation_doi".to_string(), "10.1000/xyz".to_string())));
    }

    #[test]
    fn chunk_text_splits_long_paragraphs_and_keeps_short_ones() {
        let short = "first\n\nsecond";
        assert_eq!(chunk_text(short, 100), vec!["first\n\nsecond"]);
        let long = "a".repeat(25);
        let chunks = chunk_text(&long, 10);
        assert_eq!(chunks.len(), 3);
        assert!(chunks.iter().all(|c| c.chars().count() <= 10));
        assert_eq!(chunks.concat(), long);
    }

    #[test]
    fn target_language_follows_content_and_override() {
        let zh = Reference { title: "中文标题".into(), ..Default::default() };
        let en = Reference { title: "English title".into(), ..Default::default() };
        assert_eq!(target_lang(&zh, None), "English");
        assert_eq!(target_lang(&en, None), "Simplified Chinese");
        assert_eq!(target_lang(&en, Some("en")), "English");
        assert_eq!(target_lang(&zh, Some("zh")), "Simplified Chinese");
    }

    #[test]
    fn pdf_slug_prefers_doi_and_sanitizes() {
        let r = Reference { doi: "10.1000/abc def".into(), title: "t".into(), ..Default::default() };
        assert_eq!(pdf_slug(&r), "10.1000_abc_def");
        let r2 = Reference { title: "A: Title?/Test".into(), ..Default::default() };
        assert_eq!(pdf_slug(&r2), "A_TitleTest");
    }
}
