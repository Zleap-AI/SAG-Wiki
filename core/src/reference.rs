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
        Action::Collections => Ok(serde_json::to_value(service.store.collections()?)?),
        Action::CreateCollection { name, parent } => {
            Ok(serde_json::to_value(service.store.create_collection(&name, parent.as_deref())?)?)
        }
        Action::RenameCollection { id, name } => {
            Ok(serde_json::to_value(service.store.rename_collection(&id, &name)?)?)
        }
        Action::DeleteCollection { id } => {
            service.store.delete_collection(&id)?;
            Ok(serde_json::Value::Null)
        }
        Action::ReorderCollection { id, sort } => {
            service.store.reorder_collection(&id, sort)?;
            Ok(serde_json::Value::Null)
        }
        Action::ItemNotes { item_id } => Ok(serde_json::to_value(service.store.item_notes(&item_id)?)?),
        Action::AttachItemNote { item_id, title, content } => {
            Ok(serde_json::to_value(service.store.attach_item_note(&item_id, &title, &content)?)?)
        }
        Action::DetachItemNote { id } => {
            service.store.detach_item_note(&id)?;
            Ok(serde_json::Value::Null)
        }
        Action::Annotations { item_id } => Ok(serde_json::to_value(service.store.annotations(&item_id)?)?),
        Action::AddAnnotation { annotation } => {
            Ok(serde_json::to_value(service.store.add_annotation(&annotation)?)?)
        }
        Action::DeleteAnnotation { id } => {
            service.store.delete_annotation(&id)?;
            Ok(serde_json::Value::Null)
        }
        Action::RenderCsl { ids, style } => {
            let items = select_references(service, &ids)?;
            let style = style.as_deref().unwrap_or("apa");
            let resolved = resolve_csl_style(service, style)?;
            Ok(serde_json::json!({ "style": style, "entries": crate::reference_ext::render_csl_style(&items, &resolved) }))
        }
        Action::Export { format, ids } => {
            let items = select_references(service, &ids)?;
            let text = export_references(&items, &format)?;
            Ok(serde_json::json!({ "format": format, "text": text }))
        }
        Action::Connector { title, url, authors, summary, doi } => {
            let title = title.trim().to_string();
            anyhow::ensure!(!title.is_empty() || !url.trim().is_empty(), "缺少页面标题或地址");
            let reference = Reference { kind: "web".into(), title: if title.is_empty() { url.trim().to_string() } else { title }, url: url.trim().to_string(), authors, summary, doi: doi.trim().to_string(), tags: vec!["Connector".into()], ..Default::default() };
            Ok(serde_json::to_value(service.store.save_reference(&reference)?)?)
        }
        Action::Trash => Ok(serde_json::to_value(service.store.trash()?)?),
        Action::RestoreReference { id } => Ok(serde_json::to_value(service.store.restore_reference(&id)?)?),
        Action::PurgeReference { id } => {
            service.store.purge_reference(&id)?;
            Ok(serde_json::Value::Null)
        }
        Action::EmptyTrash => Ok(serde_json::json!(service.store.empty_trash()?)),
        Action::UndoDelete => Ok(serde_json::to_value(service.store.undo_delete()?)?),
        Action::BatchDelete { ids } => Ok(serde_json::json!(service.store.batch_delete(&ids)?)),
        Action::BatchRestore { ids } => Ok(serde_json::json!(service.store.batch_restore(&ids)?)),
        Action::BatchPurge { ids } => Ok(serde_json::json!(service.store.batch_purge(&ids)?)),
        Action::BatchAddToCollection { ids, collection } => Ok(serde_json::json!(service.store.batch_add_to_collection(&ids, &collection)?)),
        Action::BatchRemoveFromCollection { ids, collection } => Ok(serde_json::json!(service.store.batch_remove_from_collection(&ids, &collection)?)),
        Action::BatchTag { ids, tags } => Ok(serde_json::json!(service.store.batch_tag(&ids, &tags)?)),
        Action::BatchMoveCollection { ids, from, to } => Ok(serde_json::json!(service.store.batch_move_collection(&ids, &from, &to)?)),
        Action::MergeReferences { ids } => Ok(serde_json::to_value(service.store.merge_references(&ids)?)?),
        Action::DuplicateGroups => Ok(serde_json::to_value(service.store.duplicate_groups()?)?),
        Action::SearchReferences { query } => Ok(serde_json::to_value(service.store.search_references(&query)?)?),
        Action::Attachments { item_id } => Ok(serde_json::to_value(service.store.attachments(&item_id)?)?),
        Action::AddAttachment { attachment } => Ok(serde_json::to_value(service.store.add_attachment(&attachment)?)?),
        Action::DeleteAttachment { id } => {
            service.store.delete_attachment(&id)?;
            Ok(serde_json::Value::Null)
        }
        Action::DedupeAttachments { item_id } => Ok(serde_json::json!(service.store.dedupe_attachments(item_id.as_deref())?)),
        Action::Relations { item_id } => Ok(serde_json::to_value(service.store.relations(&item_id)?)?),
        Action::AddRelation { item_id, related_id } => {
            service.store.add_relation(&item_id, &related_id)?;
            Ok(serde_json::Value::Null)
        }
        Action::RemoveRelation { item_id, related_id } => {
            service.store.remove_relation(&item_id, &related_id)?;
            Ok(serde_json::Value::Null)
        }
        Action::SavedSearches => Ok(serde_json::to_value(service.store.saved_searches()?)?),
        Action::SaveSearch { name, query, sort, collection, tag } => {
            Ok(serde_json::to_value(service.store.save_search(&name, &query, sort.as_deref(), collection.as_deref(), tag.as_deref())?)?)
        }
        Action::DeleteSavedSearch { id } => {
            service.store.delete_saved_search(&id)?;
            Ok(serde_json::Value::Null)
        }
        Action::TagsInfo => Ok(serde_json::to_value(service.store.tags_info()?)?),
        Action::SetTagColor { tag, color } => {
            service.store.set_tag_color(&tag, &color)?;
            Ok(serde_json::Value::Null)
        }
        Action::AutoTagRules => Ok(serde_json::to_value(service.store.auto_tag_rules()?)?),
        Action::AddAutoTagRule { pattern, tag } => Ok(serde_json::to_value(service.store.add_auto_tag_rule(&pattern, &tag)?)?),
        Action::DeleteAutoTagRule { id } => {
            service.store.delete_auto_tag_rule(&id)?;
            Ok(serde_json::Value::Null)
        }
        Action::ApplyAutoTags => Ok(serde_json::json!(service.store.apply_auto_tags()?)),
        Action::CslStyles => {
            let mut styles: Vec<serde_json::Value> = crate::reference_ext::csl_styles_catalog()
                .into_iter()
                .map(|(id, label)| serde_json::json!({"id": id, "label": label}))
                .collect();
            let custom = custom_csl_styles(service)?;
            for (name, base) in custom {
                styles.push(serde_json::json!({"id": name, "label": format!("{name} ({base})"), "base": base}));
            }
            Ok(serde_json::Value::Array(styles))
        }
        Action::ImportCslStyle { name, base } => {
            let name = name.trim().to_string();
            anyhow::ensure!(!name.is_empty(), "样式名不能为空");
            let known = crate::reference_ext::csl_styles_catalog().iter().any(|(id, _)| *id == base.as_str());
            anyhow::ensure!(known, "不支持的基础样式：{base}");
            let mut custom = custom_csl_styles(service)?;
            custom.retain(|(n, _)| n != &name);
            custom.push((name.clone(), base.clone()));
            service.store.set_setting("csl_custom_styles", &serde_json::to_string(&custom)?)?;
            Ok(serde_json::json!({"name": name, "base": base}))
        }
        Action::ImportBiblatex { text } => Ok(serde_json::to_value(service.store.import_biblatex(&text)?)?),
        Action::ImportZotero { text } => Ok(serde_json::to_value(service.store.import_zotero(&text)?)?),
        Action::ImportEndnote { text } => Ok(serde_json::to_value(service.store.import_endnote(&text)?)?),
        Action::ReaderPages { id } => {
            let item = select_references(service, &[id.clone()])?.into_iter().next().ok_or_else(|| anyhow!("未找到文献：{id}"))?;
            let path = item.file_path.clone().ok_or_else(|| anyhow!("该文献没有可阅读的附件"))?;
            Ok(serde_json::to_value(crate::reference_ext::reader_pages(std::path::Path::new(&path))?)?)
        }
        Action::Feeds => Ok(serde_json::to_value(service.store.feeds()?)?),
        Action::AddFeed { url } => Ok(serde_json::to_value(service.store.add_feed(&url)?)?),
        Action::DeleteFeed { id } => {
            service.store.delete_feed(&id)?;
            Ok(serde_json::Value::Null)
        }
        Action::FetchFeed { id } => {
            let feed = service.store.feed(&id)?;
            let client = reqwest::Client::builder().timeout(Duration::from_secs(20)).build()?;
            let res = client.get(&feed.url).send().await?;
            let body = res.bytes().await?;
            let refs = crate::reference_ext::parse_feed_references(&body)?;
            let mut saved = Vec::new();
            for r in refs {
                saved.push(service.store.save_reference(&r)?);
            }
            service.store.mark_feed_fetched(&id)?;
            Ok(serde_json::to_value(saved)?)
        }
        Action::GroupLibraries => Ok(serde_json::to_value(service.store.group_libraries()?)?),
        Action::CreateGroupLibrary { name } => Ok(serde_json::to_value(service.store.create_group_library(&name)?)?),
        Action::DeleteGroupLibrary { id } => {
            service.store.delete_group_library(&id)?;
            Ok(serde_json::Value::Null)
        }
        Action::GroupSnapshot { id } => Ok(serde_json::json!(service.store.group_snapshot(&id)?)),
        Action::GroupImport { id, snapshot } => Ok(serde_json::json!(service.store.group_import(&id, &snapshot)?)),
        Action::SyncConfig => Ok(serde_json::to_value(service.store.sync_config()?)?),
        Action::SaveSyncConfig { config } => Ok(serde_json::to_value(service.store.save_sync_config(&config)?)?),
        Action::SyncSnapshot => Ok(serde_json::json!(service.store.sync_snapshot()?)),
        Action::SyncMerge { snapshot } => Ok(serde_json::json!(service.store.sync_merge(&snapshot)?)),
        Action::SyncPush => {
            let cfg = service.store.sync_config()?;
            let snap = service.store.sync_snapshot()?;
            crate::reference_ext::webdav_sync(&cfg, Some(&snap)).await?;
            let cfg = service.store.mark_synced()?;
            Ok(serde_json::to_value(cfg)?)
        }
        Action::SyncPull => {
            let cfg = service.store.sync_config()?;
            let text = crate::reference_ext::webdav_sync(&cfg, None).await?;
            let added = service.store.sync_merge(&text)?;
            service.store.mark_synced()?;
            Ok(serde_json::json!({ "added": added }))
        }
    }
}

fn custom_csl_styles(service: &Service) -> Result<Vec<(String, String)>> {
    Ok(service.store.setting("csl_custom_styles")?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default())
}

fn resolve_csl_style(service: &Service, style: &str) -> Result<String> {
    if let Some((_, base)) = custom_csl_styles(service)?.into_iter().find(|(name, _)| name == style) {
        return Ok(base);
    }
    Ok(style.to_string())
}

fn select_references(service: &Service, ids: &[String]) -> Result<Vec<Reference>> {
    let all = service.store.references()?;
    if ids.is_empty() {
        return Ok(all);
    }
    let mut picked = Vec::new();
    for id in ids {
        picked.push(all.iter().find(|r| &r.id == id).cloned().ok_or_else(|| anyhow!("未找到文献：{id}"))?);
    }
    Ok(picked)
}

pub fn export_references(items: &[Reference], format: &str) -> Result<String> {
    match format.to_ascii_lowercase().as_str() {
        "biblatex" | "bib" => Ok(to_biblatex(items)),
        "zotero" | "zotero_json" => Ok(to_zotero_json(items)),
        "endnote" | "endnote_xml" => Ok(to_endnote_xml(items)),
        "ris" => Ok(to_ris(items)),
        "bibtex" => Ok(crate::reference_ext::to_bibtex(items)),
        other => Err(anyhow!("不支持的导出格式：{other}")),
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

pub fn csl_type(kind: &str) -> &'static str {
    match kind {
        "article" | "article-journal" => "article-journal",
        "book" => "book",
        "incollection" | "chapter" => "chapter",
        "inproceedings" | "conference" | "paper-conference" => "paper-conference",
        "thesis" => "thesis",
        "report" => "report",
        _ => "document",
    }
}

pub fn normalize_author(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() || name.contains(',') {
        return name.to_string();
    }
    let parts: Vec<&str> = name.split_whitespace().collect();
    if parts.len() < 2 {
        return name.to_string();
    }
    let family = parts[parts.len() - 1];
    let given = parts[..parts.len() - 1].join(" ");
    format!("{family}, {given}")
}

pub fn normalize_tag(tag: &str) -> String {
    tag.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn initials(given: &str) -> String {
    given
        .split_whitespace()
        .filter_map(|p| p.chars().next())
        .map(|c| format!("{}.", c.to_uppercase()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn apa_authors(authors: &[String]) -> String {
    let names: Vec<String> = authors
        .iter()
        .map(|a| {
            let n = normalize_author(a);
            match n.split_once(", ") {
                Some((family, given)) => format!("{family}, {}", initials(given)),
                None => n,
            }
        })
        .collect();
    match names.len() {
        0 => String::new(),
        1 => names[0].clone(),
        _ => format!("{}, & {}", names[..names.len() - 1].join(", "), names[names.len() - 1]),
    }
}

fn ieee_authors(authors: &[String]) -> String {
    authors
        .iter()
        .map(|a| {
            let n = normalize_author(a);
            match n.split_once(", ") {
                Some((family, given)) => format!("{} {family}", initials(given)),
                None => n,
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn csl_author_date(r: &Reference) -> String {
    let authors = apa_authors(&r.authors);
    let year = r.year.map(|y| y.to_string()).unwrap_or_else(|| "n.d.".to_string());
    let head = if authors.is_empty() { format!("{year}.") } else { format!("{authors} ({year}).") };
    let mut out = format!("{head} {}.", r.title.trim());
    if !r.venue.trim().is_empty() {
        out.push_str(&format!(" {}", r.venue.trim()));
        if !r.volume.trim().is_empty() {
            out.push_str(&format!(", {}", r.volume.trim()));
            if !r.issue.trim().is_empty() {
                out.push_str(&format!("({})", r.issue.trim()));
            }
        }
        if !r.pages.trim().is_empty() {
            out.push_str(&format!(", {}", r.pages.trim()));
        }
        out.push('.');
    }
    if !r.doi.trim().is_empty() {
        out.push_str(&format!(" https://doi.org/{}", r.doi.trim()));
    }
    out
}

fn csl_numeric(index: usize, r: &Reference) -> String {
    let authors = ieee_authors(&r.authors);
    let mut out = format!("[{index}] ");
    if !authors.is_empty() {
        out.push_str(&format!("{authors}, "));
    }
    out.push_str(&format!("\"{},\"", r.title.trim()));
    if !r.venue.trim().is_empty() {
        out.push_str(&format!(" {}", r.venue.trim()));
        if !r.volume.trim().is_empty() {
            out.push_str(&format!(", vol. {}", r.volume.trim()));
        }
        if !r.issue.trim().is_empty() {
            out.push_str(&format!(", no. {}", r.issue.trim()));
        }
        if !r.pages.trim().is_empty() {
            out.push_str(&format!(", pp. {}", r.pages.trim()));
        }
    }
    if let Some(y) = r.year {
        if r.venue.trim().is_empty() {
            out.push_str(&format!(" {y}"));
        } else {
            out.push_str(&format!(", {y}"));
        }
    }
    out.push('.');
    if !r.doi.trim().is_empty() {
        out.push_str(&format!(" https://doi.org/{}", r.doi.trim()));
    }
    out
}

/// 渲染参考文献表；style 为 numeric/ieee 时用数字编号，其余按作者-年份格式。
pub fn render_csl(items: &[Reference], style: &str) -> Vec<String> {
    let numeric = matches!(style.to_ascii_lowercase().as_str(), "numeric" | "ieee" | "vancouver" | "number");
    items
        .iter()
        .enumerate()
        .map(|(i, r)| if numeric { csl_numeric(i + 1, r) } else { csl_author_date(r) })
        .collect()
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn citation_key(r: &Reference, index: usize, used: &mut std::collections::HashSet<String>) -> String {
    let family = r.authors.first().map(|a| normalize_author(a).split(',').next().unwrap_or("").to_string()).unwrap_or_default();
    let base: String = format!("{}{}", family, r.year.map(|y| y.to_string()).unwrap_or_default())
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    let mut key = if base.is_empty() { format!("ref{}", index + 1) } else { base };
    let mut n = 1;
    while !used.insert(key.clone()) {
        n += 1;
        key = format!("{key}{n}");
    }
    key
}

fn push_field(out: &mut String, name: &str, value: &str) {
    if !value.trim().is_empty() {
        out.push_str(&format!("  {name} = {{{}}},\n", value.trim()));
    }
}

pub fn to_biblatex(items: &[Reference]) -> String {
    let mut used = std::collections::HashSet::new();
    let mut out = String::new();
    for (i, r) in items.iter().enumerate() {
        let key = citation_key(r, i, &mut used);
        let entry_type = match csl_type(&r.kind) {
            "article-journal" => "article",
            "book" => "book",
            "chapter" => "incollection",
            "paper-conference" => "inproceedings",
            "thesis" => "phdthesis",
            "report" => "techreport",
            _ => "misc",
        };
        out.push_str(&format!("@{entry_type}{{{key},\n"));
        push_field(&mut out, "title", &r.title);
        let authors: Vec<String> = r.authors.iter().map(|a| normalize_author(a)).collect();
        push_field(&mut out, "author", &authors.join(" and "));
        push_field(&mut out, if entry_type == "article" { "journal" } else { "booktitle" }, &r.venue);
        push_field(&mut out, "year", &r.year.map(|y| y.to_string()).unwrap_or_default());
        push_field(&mut out, "volume", &r.volume);
        push_field(&mut out, "number", &r.issue);
        push_field(&mut out, "pages", &r.pages);
        push_field(&mut out, "publisher", &r.publisher);
        push_field(&mut out, "isbn", &r.isbn);
        push_field(&mut out, "doi", &r.doi);
        push_field(&mut out, "url", &r.url);
        out.push_str("}\n\n");
    }
    out
}

pub fn to_zotero_json(items: &[Reference]) -> String {
    let zotero_type = |kind: &str| match csl_type(kind) {
        "article-journal" => "journalArticle",
        "book" => "book",
        "chapter" => "bookSection",
        "paper-conference" => "conferencePaper",
        "thesis" => "thesis",
        "report" => "report",
        _ => "document",
    };
    let list: Vec<serde_json::Value> = items
        .iter()
        .map(|r| {
            let creators: Vec<serde_json::Value> = r
                .authors
                .iter()
                .map(|a| {
                    let n = normalize_author(a);
                    match n.split_once(", ") {
                        Some((last, first)) => serde_json::json!({"creatorType": "author", "firstName": first, "lastName": last}),
                        None => serde_json::json!({"creatorType": "author", "name": n}),
                    }
                })
                .collect();
            serde_json::json!({
                "key": r.id,
                "itemType": zotero_type(&r.kind),
                "title": r.title,
                "creators": creators,
                "date": r.year.map(|y| y.to_string()).unwrap_or_default(),
                "publicationTitle": r.venue,
                "volume": r.volume,
                "issue": r.issue,
                "pages": r.pages,
                "publisher": r.publisher,
                "ISBN": r.isbn,
                "DOI": r.doi,
                "url": r.url,
                "abstractNote": r.summary,
                "tags": r.tags.iter().map(|t| serde_json::json!({"tag": t})).collect::<Vec<_>>(),
                "collections": r.collections,
            })
        })
        .collect();
    serde_json::to_string_pretty(&list).unwrap_or_else(|_| "[]".into())
}

pub fn to_endnote_xml(items: &[Reference]) -> String {
    let ref_type = |kind: &str| match csl_type(kind) {
        "article-journal" => ("Journal Article", 17),
        "book" => ("Book", 6),
        "chapter" => ("Book Section", 5),
        "paper-conference" => ("Conference Paper", 47),
        "thesis" => ("Thesis", 32),
        "report" => ("Report", 28),
        _ => ("Generic", 13),
    };
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xml>\n<records>\n");
    for r in items {
        let (name, code) = ref_type(&r.kind);
        out.push_str("  <record>\n");
        out.push_str(&format!("    <ref-type name=\"{name}\">{code}</ref-type>\n"));
        out.push_str("    <contributors><authors>");
        for a in &r.authors {
            out.push_str(&format!("<author>{}</author>", xml_escape(a)));
        }
        out.push_str("</authors></contributors>\n");
        out.push_str(&format!("    <titles><title>{}</title>", xml_escape(&r.title)));
        if !r.venue.is_empty() {
            out.push_str(&format!("<secondary-title>{}</secondary-title>", xml_escape(&r.venue)));
        }
        out.push_str("</titles>\n");
        if let Some(y) = r.year {
            out.push_str(&format!("    <dates><year>{y}</year></dates>\n"));
        }
        if !r.doi.is_empty() {
            out.push_str(&format!("    <electronic-resource-num>{}</electronic-resource-num>\n", xml_escape(&r.doi)));
        }
        if !r.pages.is_empty() {
            out.push_str(&format!("    <pages>{}</pages>\n", xml_escape(&r.pages)));
        }
        if !r.publisher.is_empty() {
            out.push_str(&format!("    <publisher>{}</publisher>\n", xml_escape(&r.publisher)));
        }
        out.push_str("  </record>\n");
    }
    out.push_str("</records>\n</xml>");
    out
}

pub fn to_ris(items: &[Reference]) -> String {
    let ris_type = |kind: &str| match csl_type(kind) {
        "article-journal" => "JOUR",
        "book" => "BOOK",
        "chapter" => "CHAP",
        "paper-conference" => "CONF",
        "thesis" => "THES",
        "report" => "RPRT",
        _ => "GEN",
    };
    let mut out = String::new();
    for r in items {
        out.push_str(&format!("TY  - {}\n", ris_type(&r.kind)));
        if !r.title.is_empty() {
            out.push_str(&format!("TI  - {}\n", r.title));
        }
        for a in &r.authors {
            out.push_str(&format!("AU  - {}\n", a));
        }
        if let Some(y) = r.year {
            out.push_str(&format!("PY  - {y}\n"));
        }
        if !r.venue.is_empty() {
            out.push_str(&format!("JO  - {}\n", r.venue));
        }
        if !r.volume.is_empty() {
            out.push_str(&format!("VL  - {}\n", r.volume));
        }
        if !r.issue.is_empty() {
            out.push_str(&format!("IS  - {}\n", r.issue));
        }
        if !r.pages.is_empty() {
            out.push_str(&format!("SP  - {}\n", r.pages));
        }
        if !r.doi.is_empty() {
            out.push_str(&format!("DO  - {}\n", r.doi));
        }
        if !r.url.is_empty() {
            out.push_str(&format!("UR  - {}\n", r.url));
        }
        if !r.summary.is_empty() {
            out.push_str(&format!("AB  - {}\n", r.summary));
        }
        for t in &r.tags {
            out.push_str(&format!("KW  - {t}\n"));
        }
        out.push_str("ER  - \n\n");
    }
    out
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

    #[test]
    fn csl_renders_author_date_and_numeric() {
        let r = Reference {
            kind: "article".into(),
            title: "A Study of Things".into(),
            authors: vec!["Alice Smith".into(), "Bob Jones".into()],
            year: Some(2024),
            venue: "Journal of Tests".into(),
            volume: "12".into(),
            issue: "3".into(),
            pages: "45-67".into(),
            doi: "10.1000/abc".into(),
            ..Default::default()
        };
        let apa = render_csl(&[r.clone()], "apa");
        assert_eq!(apa, vec!["Smith, A., & Jones, B. (2024). A Study of Things. Journal of Tests, 12(3), 45-67. https://doi.org/10.1000/abc".to_string()]);
        let second = Reference { title: "Second".into(), authors: vec!["Carol Lee".into()], year: Some(2021), ..Default::default() };
        let ieee = render_csl(&[r.clone(), second], "numeric");
        assert!(ieee[0].starts_with("[1] A. Smith, B. Jones, \"A Study of Things,\" Journal of Tests, vol. 12, no. 3, pp. 45-67, 2024."));
        assert_eq!(ieee[1], "[2] C. Lee, \"Second,\" 2021.");
        let fallback = render_csl(&[r], "unknown");
        assert_eq!(fallback, apa);
    }

    #[test]
    fn normalizes_authors_and_maps_csl_types() {
        assert_eq!(normalize_author("Alice Smith"), "Smith, Alice");
        assert_eq!(normalize_author("Alice B. Smith"), "Smith, Alice B.");
        assert_eq!(normalize_author("Smith, Alice"), "Smith, Alice");
        assert_eq!(normalize_author("Consortium"), "Consortium");
        assert_eq!(normalize_author("  "), "");
        assert_eq!(normalize_tag("  Deep   Learning "), "deep learning");
        assert_eq!(csl_type("article"), "article-journal");
        assert_eq!(csl_type("book"), "book");
        assert_eq!(csl_type("chapter"), "chapter");
        assert_eq!(csl_type("conference"), "paper-conference");
        assert_eq!(csl_type("thesis"), "thesis");
        assert_eq!(csl_type("weird"), "document");
    }

    #[test]
    fn exports_biblatex_zotero_endnote_ris() {
        let r = Reference {
            kind: "article".into(),
            title: "A Study of Things".into(),
            authors: vec!["Alice Smith".into(), "Bob Jones".into()],
            year: Some(2024),
            venue: "Journal of Tests".into(),
            volume: "12".into(),
            issue: "3".into(),
            pages: "45-67".into(),
            doi: "10.1000/abc".into(),
            ..Default::default()
        };
        let bib = to_biblatex(&[r.clone()]);
        assert!(bib.starts_with("@article{smith2024,"), "{bib}");
        assert!(bib.contains("author = {Smith, Alice and Jones, Bob}"));
        assert!(bib.contains("title = {A Study of Things}"));
        let zotero: serde_json::Value = serde_json::from_str(&to_zotero_json(&[r.clone()])).unwrap();
        assert_eq!(zotero[0]["itemType"], "journalArticle");
        assert_eq!(zotero[0]["creators"][0]["lastName"], "Smith");
        assert_eq!(zotero[0]["DOI"], "10.1000/abc");
        let xml = to_endnote_xml(&[r.clone()]);
        assert!(xml.contains("<ref-type name=\"Journal Article\">17</ref-type>"));
        assert!(xml.contains("<title>A Study of Things</title>"));
        let ris = to_ris(&[r]);
        assert!(ris.contains("TY  - JOUR\n"));
        assert!(ris.contains("TI  - A Study of Things\n"));
        assert!(ris.contains("AU  - Alice Smith\n"));
        assert!(ris.trim_end().ends_with("ER  -"));
    }
}
