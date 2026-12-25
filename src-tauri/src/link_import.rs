use crate::{channel::images, error, rpc, AppState, CommandResult, Operation};
use reqwest::{header, redirect, Client, Url};
use sag_client::public_http::{public_ip, PublicDns};
use serde::Serialize;
use std::{path::Path, sync::Arc, time::Duration};
use tauri::State;

const MAX_HTML: usize = 10 * 1024 * 1024;

#[derive(Serialize)]
pub struct WebPage {
    url: String,
    html: String,
}

// PublicDns checks hostnames. Literal IPs bypass DNS, including on redirects.
fn allowed(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|host| {
            host.trim_matches(['[', ']'])
                .parse()
                .map_or_else(|_| url.domain().is_some(), public_ip)
        })
}

#[tauri::command]
pub async fn fetch_link_page(url: String) -> CommandResult<WebPage> {
    let url = Url::parse(&url).map_err(|_| "请输入有效的网页地址")?;
    if !allowed(&url) {
        return Err("仅支持公开的 HTTP 或 HTTPS 网页".into());
    }
    let client = Client::builder()
        .no_proxy()
        .dns_resolver(Arc::new(PublicDns))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() > 5 || !allowed(attempt.url()) {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .timeout(Duration::from_secs(25))
        .user_agent("SAG Wiki/1.0")
        .build()
        .map_err(error)?;
    let mut response = client
        .get(url)
        .header(header::ACCEPT, "text/html, application/xhtml+xml")
        .send()
        .await
        .map_err(error)?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let mime = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(|value| value.trim().to_ascii_lowercase());
    if !matches!(mime.as_deref(), Some("text/html" | "application/xhtml+xml")) {
        return Err("链接未返回 HTML 网页".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(error)? {
        if bytes.len() + chunk.len() > MAX_HTML {
            return Err("网页超过 10 MiB".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let html = String::from_utf8(bytes).map_err(|_| "网页编码不支持，请使用浏览器剪藏")?;
    if html.trim().is_empty() {
        return Err("未提取到正文，请使用浏览器剪藏".into());
    }
    Ok(WebPage {
        url: response.url().to_string(),
        html,
    })
}

#[tauri::command]
pub async fn localize_link_images(
    folder: String,
    markdown: String,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<(String, usize)> {
    let authorized = rpc(&state, Operation::AuthorizePath { path: folder, reveal: false }).await?;
    let dir = Path::new(authorized.as_str().unwrap());
    images::localize(dir, markdown, None).await.map_err(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_initial_and_redirect_urls() {
        for invalid in [
            "file:///etc/hosts",
            "https://user:pass@example.org/",
            "http://127.1",
            "http://[::ffff:127.0.0.1]/",
            "http://169.254.169.254/",
            "https://192.168.1.1/",
            "http://[::1]/",
        ] {
            assert!(!allowed(&Url::parse(invalid).unwrap()), "{invalid}");
        }
        assert!(allowed(&Url::parse("https://example.org/article").unwrap()));
    }
}
