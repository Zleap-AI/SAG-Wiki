use super::{response, ApiError, HttpResponse};
use crate::{chat_image, service::Service};
use http_body_util::{BodyExt, Limited};
use hyper::{body::Incoming, header, Method, Request, StatusCode};
use percent_encoding::percent_decode_str;
use std::time::Duration;

const MAX_CHAT_IMAGE_BYTES: usize = 20 * 1024 * 1024;

fn name(request: &Request<Incoming>) -> String {
    request
        .uri()
        .query()
        .unwrap_or_default()
        .split('&')
        .find_map(|pair| pair.strip_prefix("name="))
        .map(|value| percent_decode_str(value).decode_utf8_lossy().into_owned())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "照片".into())
}

pub(super) async fn upload(
    request: Request<Incoming>,
    service: &Service,
) -> Result<HttpResponse, ApiError> {
    if request.method() != Method::POST {
        return Err(ApiError::new(
            StatusCode::METHOD_NOT_ALLOWED,
            "method_not_allowed",
            "HTTP 方法不受支持",
        ));
    }
    if request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        != Some("application/octet-stream")
    {
        return Err(ApiError::bad("需要 application/octet-stream"));
    }
    let name = name(&request);
    let collected = tokio::time::timeout(
        Duration::from_secs(30),
        Limited::new(request.into_body(), MAX_CHAT_IMAGE_BYTES).collect(),
    )
    .await
    .map_err(|_| ApiError::bad("照片上传超时"))?
    .map_err(|_| ApiError::bad("照片不得超过 20 MiB"))?;
    let bytes = collected.to_bytes();
    let extension = chat_image::detect_extension(&bytes)
        .ok_or_else(|| ApiError::bad("不支持的聊天图片格式"))?;
    let meta = chat_image::store(&service.data_dir, &name, extension, &bytes)
        .map_err(|error| ApiError::bad(error.to_string()))?;
    let value = serde_json::to_value(meta).map_err(|error| ApiError::bad(error.to_string()))?;
    Ok(response(StatusCode::OK, value))
}
