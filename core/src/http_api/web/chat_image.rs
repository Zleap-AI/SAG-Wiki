use super::{response, ApiError, HttpResponse};
use crate::chat_image;
use http_body_util::{BodyExt, Limited};
use hyper::{body::{Body, Bytes}, header, Method, Request, StatusCode};
use percent_encoding::percent_decode_str;
use sag_protocol::photo;
use std::{path::Path, time::Duration};

fn name<B>(request: &Request<B>) -> String {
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

pub(super) async fn upload<B>(request: Request<B>, data: &Path) -> Result<HttpResponse, ApiError>
where
    B: Body<Data = Bytes>,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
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
    let directory = data.to_owned();
    let generation = tokio::task::spawn_blocking(move || photo::AttachmentGeneration::capture(&directory))
        .await.map_err(ApiError::internal)?.map_err(ApiError::internal)?;
    let collected = tokio::time::timeout(
        Duration::from_secs(30),
        Limited::new(request.into_body(), photo::MAX_BYTES).collect(),
    )
    .await
    .map_err(|_| ApiError::bad("照片上传超时"))?
    .map_err(|_| ApiError::bad("照片不得超过 20 MiB"))?;
    let bytes = collected.to_bytes();
    let extension = chat_image::detect_extension(&bytes)
        .ok_or_else(|| ApiError::bad("不支持的聊天图片格式"))?;
    let directory = data.to_owned();
    let meta = tokio::task::spawn_blocking(move || chat_image::store_upload(&directory, &name, extension, &bytes, generation))
        .await.map_err(ApiError::internal)?.map_err(|error| ApiError::bad(error.to_string()))?;
    let value = serde_json::to_value(meta).map_err(|error| ApiError::bad(error.to_string()))?;
    Ok(response(StatusCode::OK, value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::{Full, StreamBody};
    use hyper::body::Frame;
    use tokio::sync::oneshot;

    fn request<B>(body: B) -> Request<B> {
        Request::post("/web/chat-image?name=family.png")
            .header(header::CONTENT_TYPE, "application/octet-stream").body(body).unwrap()
    }

    #[tokio::test]
    async fn upload_started_before_clear_cannot_restore_chat_photos() {
        let temp = tempfile::tempdir().unwrap();
        let directory = temp.path().to_owned();
        std::fs::write(directory.join("chat-images.lock"), []).unwrap();
        let png = Bytes::from_static(include_bytes!("../../../assets/image-probe.png"));
        let (started, reading) = oneshot::channel();
        let (finish, resume) = oneshot::channel();
        let content = png.clone();
        let body = StreamBody::new(futures_util::stream::once(async move {
            started.send(()).unwrap();
            resume.await.unwrap();
            Ok::<_, std::io::Error>(Frame::data(content))
        }));
        let data = directory.clone();
        let pending = tokio::spawn(async move { upload(request(body), &data).await });
        reading.await.unwrap();
        let data = directory.clone();
        tokio::time::timeout(Duration::from_secs(5), tokio::task::spawn_blocking(move || photo::clear_attachments(&data)))
            .await.expect("clearing must not wait for an upload body").unwrap().unwrap();
        finish.send(()).unwrap();
        let error = pending.await.unwrap().unwrap_err();
        assert_eq!(error.message, "照片附件不存在，请重新选择");
        let attachments = directory.join(photo::ATTACHMENT_DIRECTORY);
        assert!(!attachments.exists());
        assert_eq!(upload(request(Full::new(png)), &directory).await.unwrap().status(), StatusCode::OK);
        assert_eq!(std::fs::read_dir(attachments).unwrap().count(), 2);
    }
}
