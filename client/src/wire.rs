use anyhow::{bail, Context, Result};
use sag_protocol::{Frame, MAX_FRAME, MAX_MESSAGE};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt};

#[derive(Serialize, Deserialize)]
struct Part {
    data: String,
    last: bool,
}

pub async fn write(writer: &mut (impl AsyncWrite + Unpin), frame: &Frame) -> Result<()> {
    let data = serde_json::to_string(frame)?;
    if data.len() > MAX_MESSAGE {
        bail!("消息超过 64 MiB，请缩小文件或查询范围")
    }
    let mut offset = 0;
    while offset < data.len() {
        let mut end = (offset + 32 * 1024).min(data.len());
        while !data.is_char_boundary(end) {
            end -= 1;
        }
        let mut bytes = serde_json::to_vec(&Part {
            data: data[offset..end].into(),
            last: end == data.len(),
        })?;
        if bytes.len() > MAX_FRAME {
            bail!("通信帧超过上限")
        }
        bytes.push(b'\n');
        writer.write_all(&bytes).await?;
        offset = end;
    }
    writer.flush().await?;
    Ok(())
}

/// A message read from the wire, which may not decode into a frame this build knows.
pub enum Incoming {
    Frame(Frame),
    /// A well-formed message whose shape this build does not recognize. A newer
    /// client can send fields or variants an older service has never seen; the
    /// request id is recovered when present so the service can answer it
    /// instead of dropping a connection that carries other in-flight requests.
    Unknown { id: Option<String>, reason: String },
}

/// Assembles one chunked message; `None` means the peer closed the connection.
async fn read_message(reader: &mut (impl AsyncBufRead + Unpin)) -> Result<Option<String>> {
    let mut message = String::new();
    loop {
        let mut bytes = vec![];
        let mut limited = (&mut *reader).take((MAX_FRAME + 1) as u64);
        let read = limited.read_until(b'\n', &mut bytes);
        let count = if message.is_empty() {
            read.await?
        } else {
            tokio::time::timeout(std::time::Duration::from_secs(10), read)
                .await
                .context("分块传输超时")??
        };
        if count == 0 {
            if message.is_empty() {
                return Ok(None);
            }
            bail!("分块传输未完成，连接已断开")
        }
        if count > MAX_FRAME || !bytes.ends_with(b"\n") {
            bail!("通信帧不完整或超过上限")
        }
        let part: Part = serde_json::from_slice(&bytes).context("通信帧格式无效")?;
        if message.len() + part.data.len() > MAX_MESSAGE {
            bail!("消息超过 64 MiB")
        }
        message.push_str(&part.data);
        if part.last {
            return Ok(Some(message));
        }
    }
}

pub async fn read(reader: &mut (impl AsyncBufRead + Unpin)) -> Result<Option<Frame>> {
    let Some(message) = read_message(reader).await? else {
        return Ok(None);
    };
    Ok(Some(
        serde_json::from_str(&message).context("通信消息格式无效")?,
    ))
}

/// Reads one message without requiring this build to understand it.
pub async fn read_incoming(reader: &mut (impl AsyncBufRead + Unpin)) -> Result<Option<Incoming>> {
    let Some(message) = read_message(reader).await? else {
        return Ok(None);
    };
    match serde_json::from_str::<Frame>(&message) {
        Ok(frame) => Ok(Some(Incoming::Frame(frame))),
        Err(error) => {
            // Corrupt/non-JSON payloads remain fatal; only well-formed JSON
            // messages with unknown variants or fields degrade to `Unknown`.
            let value = serde_json::from_str::<serde_json::Value>(&message)
                .context("通信消息格式无效")?;
            // Only unknown `request` frames may be answered with a `Response`
            // carrying their id; answering an unknown `cancel` or future frame
            // would collide with a real in-flight request that shares the id.
            let id = (value.get("frame").and_then(|frame| frame.as_str()) == Some("request"))
                .then(|| {
                    value
                        .get("id")
                        .and_then(|id| id.as_str())
                        .map(str::to_owned)
                })
                .flatten();
            Ok(Some(Incoming::Unknown {
                id,
                reason: error.to_string(),
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sag_protocol::{types::Draft, Operation};
    #[tokio::test]
    async fn large_unicode_message_crosses_small_frames_without_truncation() {
        let text = "中文🙂<img src='data:image/png;base64,AAAA'>".repeat(400_000);
        let expected = text.clone();
        let frame = Frame::Request {
            id: "large".into(),
            operation: Operation::PutDraft {
                draft: Draft {
                    path: "/test.md".into(),
                    name: "test.md".into(),
                    body: text,
                    hash: "h".into(),
                    is_new: false,
                },
            },
        };
        let (mut writer, reader) = tokio::io::duplex(4096);
        let writing = tokio::spawn(async move {
            write(&mut writer, &frame).await.unwrap();
        });
        let frame = read(&mut tokio::io::BufReader::new(reader))
            .await
            .unwrap()
            .unwrap();
        let Frame::Request {
            operation: Operation::PutDraft { draft },
            ..
        } = frame
        else {
            panic!("wrong frame")
        };
        assert_eq!(draft.body, expected);
        writing.await.unwrap();
    }
    #[tokio::test]
    async fn oversized_frame_is_rejected() {
        let input = vec![b'x'; MAX_FRAME + 1];
        assert!(read(&mut tokio::io::BufReader::new(input.as_slice()))
            .await
            .err()
            .unwrap()
            .to_string()
            .contains("上限"));
    }
    async fn incoming(message: &str) -> Incoming {
        // One chunk carrying the whole message, exactly as the wire writes it.
        let mut line = serde_json::to_vec(&Part { data: message.to_owned(), last: true }).unwrap();
        line.push(b'\n');
        read_incoming(&mut tokio::io::BufReader::new(line.as_slice()))
            .await
            .unwrap()
            .unwrap()
    }
    #[tokio::test]
    async fn unknown_requests_keep_their_id_so_the_service_can_answer_them() {
        // A newer client sends an operation variant this build has never seen.
        let frame = Frame::Request { id: "req-7".into(), operation: Operation::Snapshot };
        let mut value = serde_json::to_value(&frame).unwrap();
        // Operations are adjacently tagged: {"operation":"<name>", ...fields}.
        value["operation"] = serde_json::json!({"operation": "future_operation", "config": {"provider": "local"}, "key": ""});
        let message = serde_json::to_string(&value).unwrap();
        let Incoming::Unknown { id, reason } = incoming(&message).await else {
            panic!("an unknown operation must not decode into a frame")
        };
        assert_eq!(id.as_deref(), Some("req-7"));
        assert!(reason.contains("unknown variant") || reason.contains("unknown field"), "{reason}");
    }
    #[tokio::test]
    async fn known_frames_and_id_less_messages_are_reported_separately() {
        let Incoming::Frame(Frame::Cancel { id }) = incoming(r#"{"frame":"cancel","id":"req-1"}"#).await else {
            panic!("a known frame must decode")
        };
        assert_eq!(id, "req-1");
        let Incoming::Unknown { id, .. } = incoming(r#"{"frame":"brand_new_frame"}"#).await else {
            panic!("an unknown frame must be reported")
        };
        assert_eq!(id, None);
        let Incoming::Unknown { id, .. } = incoming(r#"{"frame":"brand_new_cancel","id":"req-1"}"#).await else {
            panic!("an unknown non-request frame must not emit a request id")
        };
        assert_eq!(id, None);
    }
    #[tokio::test]
    async fn malformed_non_json_payloads_still_fail_the_connection() {
        let mut line = serde_json::to_vec(&Part { data: "{{{not-json".to_owned(), last: true }).unwrap();
        line.push(b'\n');
        let result = read_incoming(&mut tokio::io::BufReader::new(line.as_slice())).await;
        assert!(result.is_err(), "corrupt non-JSON payloads must return an error");
    }
}
