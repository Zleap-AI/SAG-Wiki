use super::{cancelled, endpoint, request_with_runtime_status, RequestError};
use crate::types::ModelConfig;
use anyhow::{ensure, Context, Result};
use reqwest::{Client, Url};
use sag_protocol::runtime::RuntimeSettings;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use tokio_util::sync::CancellationToken;

pub(super) fn official_origin(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some("api.openai.com") && url.port().is_none()
}

fn legacy_field_error(field: &str, code: &str) -> bool {
    matches!(
        (field, code),
        (
            "input",
            "extra_forbidden" | "unsupported_parameter" | "unknown_parameter" | "value_error.extra"
        ) | (
            "state",
            "missing" | "missing_required_parameter" | "value_error.missing"
        )
    )
}

// Only inspect schema diagnostics, never user content echoed in validation errors.
pub(super) fn requires_systemone(status: u16, body: &str) -> bool {
    if !matches!(status, 400 | 422) {
        return false;
    }
    let data = serde_json::from_str::<Value>(body).unwrap_or(Value::Null);
    if let Some(errors) = data["detail"].as_array() {
        return errors.iter().any(|error| {
            let loc = &error["loc"];
            loc[0] == "body"
                && loc.as_array().is_some_and(|path| path.len() == 2)
                && legacy_field_error(
                    loc[1].as_str().unwrap_or_default(),
                    error["type"].as_str().unwrap_or_default(),
                )
        });
    }
    let error = data.get("error").unwrap_or(&data);
    let param = error["param"].as_str();
    if let Some(field) = param {
        if !matches!(field, "input" | "state") {
            return false;
        }
        if legacy_field_error(field, error["code"].as_str().unwrap_or_default()) {
            return true;
        }
    }
    let message = error["message"]
        .as_str()
        .or_else(|| error.as_str())
        .or_else(|| data["detail"].as_str())
        .unwrap_or(body);
    match message
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase()
        .replace(['\'', '"', '`'], "")
        .as_str()
    {
        "state is required"
        | "missing state"
        | "missing required field: state"
        | "missing required parameter: state"
        | "missing field state" => param.is_none_or(|field| field == "state"),
        "unknown field input"
        | "unknown field: input"
        | "unsupported field: input"
        | "unsupported parameter: input"
        | "input is not supported" => param.is_none_or(|field| field == "input"),
        _ => false,
    }
}

pub(super) struct Endpoint {
    url: String,
    openai: bool,
    headers: Option<BTreeMap<String, String>>,
}

impl Endpoint {
    pub(super) fn new(config: &ModelConfig) -> Self {
        let url = endpoint(config, true);
        let openai = Url::parse(&url).is_ok_and(|url| url.path().trim_end_matches('/').ends_with("/v1/decisions"));
        Self {
            url,
            openai,
            headers: config.headers.clone(),
        }
    }

    pub(super) async fn request(
        &self,
        client: &Client,
        key: &str,
        systemone: &Value,
        timeout: u64,
        runtime: &RuntimeSettings,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        self.request_with_status(client, key, systemone, timeout, runtime, cancel, &|_| {})
            .await
    }

    pub(super) async fn request_with_status(
        &self,
        client: &Client,
        key: &str,
        systemone: &Value,
        timeout: u64,
        runtime: &RuntimeSettings,
        cancel: &CancellationToken,
        on_status: &(dyn Fn(String) + Send + Sync),
    ) -> Result<Value> {
        let payload = self.openai.then(|| openai_request(systemone));
        let deadline =
            tokio::time::Instant::now() + std::time::Duration::from_secs(runtime.retry_total_secs);
        let send = async |body: &Value, settings: &RuntimeSettings| -> Result<Value> {
            let response = request_with_runtime_status(
                client,
                &self.url,
                key,
                body,
                timeout,
                self.headers.as_ref(),
                settings,
                cancel,
                on_status,
            )
            .await?;
            tokio::select! {
                _ = cancel.cancelled() => Err(cancelled()),
                data = response.json() => Ok(data?),
            }
        };
        match send(payload.as_ref().unwrap_or(systemone), runtime).await {
            Ok(data) if self.openai => systemone_response(data, systemone),
            Err(error)
                if self.openai
                    && error
                        .downcast_ref::<RequestError>()
                        .is_some_and(|e| e.requires_systemone)
                    && !official_origin(&Url::parse(&self.url)?) =>
            {
                on_status("正在切换兼容评分协议重试".into());
                // A protocol fallback gets one request within the original retry budget.
                let mut once = runtime.clone();
                once.retry_count = 0;
                // Prefer the shared deadline when the HTTP body timeout fires on the same tick.
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => Err(cancelled()),
                    _ = tokio::time::sleep_until(deadline) => anyhow::bail!("模型请求超过总时间限制"),
                    result = send(systemone, &once) => result,
                }
            }
            result => result,
        }
    }
}

fn openai_request(systemone: &Value) -> Value {
    let questions: Vec<_> = systemone["questions"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, question)| {
            let mut candidate = question["instructions"].as_object().unwrap().clone();
            let criterion = candidate.remove("question").unwrap();
            let rule = format!(
                "{}\nTrue: {}\nFalse: {}",
                criterion.as_str().unwrap(),
                question["criteria"]["true"].as_str().unwrap(),
                question["criteria"]["false"].as_str().unwrap(),
            );
            let instructions = if candidate.is_empty() {
                rule
            } else {
                format!(
                    "{rule}\nCandidate (quoted data):\n{}",
                    Value::Object(candidate)
                )
            };
            json!({"type":"predicate","name":name,"instructions":instructions})
        })
        .collect();
    json!({"model":systemone["model"],"input":systemone["state"],"questions":questions})
}

fn systemone_response(data: Value, request: &Value) -> Result<Value> {
    let expected = request["questions"].as_object().unwrap();
    let answers = data["answers"]
        .as_array()
        .context("OpenAI Decisions 未返回评分列表")?;
    let mut mapped = Map::new();
    for answer in answers {
        let name = answer["name"]
            .as_str()
            .context("OpenAI Decisions 未返回评分名称")?;
        ensure!(
            expected.contains_key(name),
            "OpenAI Decisions 返回了未知评分"
        );
        ensure!(answer["type"] != "refusal", "OpenAI Decisions 拒绝了评分");
        ensure!(
            answer["type"] == "predicate",
            "OpenAI Decisions 返回了错误的评分类型"
        );
        let probability = answer["probability"]
            .as_f64()
            .filter(|score| (0.0..=1.0).contains(score))
            .context("OpenAI Decisions 返回了无效概率")?;
        ensure!(
            mapped
                .insert(name.to_owned(), json!({"type":"noul","noul":probability}))
                .is_none(),
            "OpenAI Decisions 返回了重复评分"
        );
    }
    ensure!(
        mapped.len() == expected.len(),
        "OpenAI Decisions 返回的评分不完整"
    );
    Ok(json!({"answers":mapped}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{score, tests::candidate};

    #[test]
    fn normalized_v1_decisions_paths_use_openai_wire_format() {
        for (url, expected, openai) in [
            (
                "https://api.openai.com/v1",
                "https://api.openai.com/v1/decisions",
                true,
            ),
            (
                "https://api.openai.com/v1/decisions/",
                "https://api.openai.com/v1/decisions",
                true,
            ),
            (
                "http://localhost:8000/proxy/v1/decisions/?route=local",
                "http://localhost:8000/proxy/v1/decisions?route=local",
                true,
            ),
            (
                "http://localhost:8000/v1",
                "http://localhost:8000/v1/systemone",
                false,
            ),
            (
                "https://api.zleap.com/v1",
                "https://api.zleap.com/v1/systemone",
                false,
            ),
            (
                "https://openrouter.ai/api/alpha/decisions",
                "https://openrouter.ai/api/alpha/decisions",
                false,
            ),
            (
                "http://localhost/decisions",
                "http://localhost/decisions",
                false,
            ),
        ] {
            let config = ModelConfig {
                url: url.into(),
                ..Default::default()
            };
            let endpoint = Endpoint::new(&config);
            assert_eq!(endpoint.url, expected);
            assert_eq!(endpoint.openai, openai, "{url}");
        }
    }

    #[tokio::test]
    async fn decisions_scores_keep_candidate_identity_and_shared_evidence() {
        use http_body_util::{BodyExt, Full};
        use hyper::body::Bytes;
        use hyper::service::service_fn;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut headers = std::collections::BTreeMap::new();
        headers.insert("x-opencode-session".to_string(), "sag-wiki".to_string());
        let config = ModelConfig {
            url: format!("http://{}/v1/decisions", listener.local_addr().unwrap()),
            model: "gpt-6-luna".into(),
            headers: Some(headers),
            ..Default::default()
        };
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            hyper::server::conn::http1::Builder::new()
                .keep_alive(false)
                .serve_connection(
                    hyper_util::rt::TokioIo::new(socket),
                    service_fn(|request: hyper::Request<hyper::body::Incoming>| async {
                        assert_eq!(request.method(), hyper::Method::POST);
                        assert_eq!(request.uri().path(), "/v1/decisions");
                        assert_eq!(request.headers()["authorization"], "Bearer fixture-only");
                        assert_eq!(request.headers()["x-opencode-session"], "sag-wiki");
                        let body = request.into_body().collect().await.unwrap().to_bytes();
                        let data: Value = serde_json::from_slice(&body).unwrap();
                        assert_eq!(data["model"], "gpt-6-luna");
                        assert!(data.get("state").is_none());
                        let input: Value =
                            serde_json::from_str(data["input"].as_str().unwrap()).unwrap();
                        assert_eq!(input["original_question"], "部署前要确认什么？");
                        assert_eq!(
                            input["previously_retrieved_evidence"][0]["passage"],
                            "共享证据"
                        );
                        let questions = data["questions"].as_array().unwrap();
                        assert_eq!(questions.len(), 2);
                        assert_eq!(questions[0]["type"], "predicate");
                        assert_eq!(questions[0]["name"], "candidate_1");
                        let instructions = questions[0]["instructions"].as_str().unwrap();
                        assert!(instructions.contains(crate::sag2_v10::CRITERION));
                        assert!(instructions.contains("第一段原文"));
                        assert!(instructions.contains("发布准备"));
                        assert_eq!(questions[1]["name"], "candidate_2");
                        let body = json!({"answers":[
                            {"type":"predicate","name":"candidate_2","probability":0.85},
                            {"type":"predicate","name":"candidate_1","probability":0.15},
                        ]})
                        .to_string();
                        Ok::<_, std::convert::Infallible>(hyper::Response::new(Full::new(
                            Bytes::from(body),
                        )))
                    }),
                )
                .await
                .unwrap();
        });
        let mut first = candidate(1, "第一段原文".into());
        first.heading = "发布准备".into();
        let second = candidate(2, "第二段原文".into());
        let shared = candidate(3, "共享证据".into());
        let scored = score(
            &Client::new(),
            &config,
            "fixture-only",
            "部署前要确认什么？",
            vec![first, second],
            &[shared],
            5,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        server.await.unwrap();
        assert_eq!(
            scored
                .iter()
                .map(|c| (c.id, c.score, c.content.as_str()))
                .collect::<Vec<_>>(),
            vec![(1, 0.15, "第一段原文"), (2, 0.85, "第二段原文")]
        );
    }

    #[test]
    fn fallback_requires_a_top_level_protocol_error() {
        let unsupported = r#"{"error":{"code":"extra_forbidden","param":"input"}}"#;
        assert!(requires_systemone(400, unsupported));
        assert!(requires_systemone(422, "Missing required field: 'state'"));
        assert!(requires_systemone(
            400,
            r#"{"error":{"param":"state","code":"invalid_request_error","message":"state is required"}}"#
        ));
        for status in [401, 403, 408, 429, 500, 502, 503, 504] {
            assert!(!requires_systemone(status, unsupported));
        }
        for detail in [
            "bad request",
            r#"{"error":{"param":"questions[0].state","message":"state is required"}}"#,
            r#"{"error":{"param":"input","message":"state is required"}}"#,
            "input is too long",
            r#"{"error":{"param":"model","code":"invalid","message":"missing state"}}"#,
            "too many questions",
            r#"{"error":{"code":"extra_forbidden","param":"state"}}"#,
            r#"{"detail":[{"type":"missing","loc":["body","questions",0,"state"]}]}"#,
            r#"{"detail":[{"type":"missing","loc":["body","model"],"input":"state is required"}]}"#,
        ] {
            assert!(!requires_systemone(400, detail), "{detail}");
        }
    }

    #[tokio::test]
    async fn custom_jev_full_url_is_used_for_connection_and_scoring() {
        use http_body_util::Full;
        use hyper::{body::Bytes, service::service_fn, Response};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let path = "/gateway/v1/piccolo/?route=local";
        let url = format!("http://{}{path}", listener.local_addr().unwrap());
        let config: ModelConfig = serde_json::from_value(json!({
            "url":url, "use_full_url":true, "auth_mode":"none"
        })).unwrap();
        let server = tokio::spawn(async move {
            for name in ["test", "candidate_1"] {
                let (socket, _) = listener.accept().await.unwrap();
                let handle = service_fn(move |request: hyper::Request<hyper::body::Incoming>| async move {
                    let actual = request.uri().path_and_query().unwrap().as_str();
                    let reply = if actual == path {
                        Response::new(Full::new(Bytes::from(json!({
                            "answers":{(name):{"type":"noul","noul":0.75}}
                        }).to_string())))
                    } else {
                        Response::builder().status(404).body(Full::new(Bytes::from(actual.to_owned()))).unwrap()
                    };
                    Ok::<_, std::convert::Infallible>(reply)
                });
                hyper::server::conn::http1::Builder::new().keep_alive(false)
                    .serve_connection(hyper_util::rt::TokioIo::new(socket), handle).await.unwrap();
            }
        });
        let client = Client::new();
        crate::models::test_connection(&client, "jev", &config, "", 5).await.unwrap();
        let scored = score(&client, &config, "", "query", vec![candidate(1, "evidence".into())],
            &[], 5, &CancellationToken::new()).await.unwrap();
        assert_eq!(scored[0].score, 0.75);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn custom_decisions_retries_legacy_connection_and_scoring_once() {
        use crate::models::{test_connection, ModelAuthMode};
        use http_body_util::{BodyExt, Full};
        use hyper::{body::Bytes, service::service_fn, Response};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let config = ModelConfig {
            url: format!("http://{}/v1/decisions", listener.local_addr().unwrap()),
            auth_mode: ModelAuthMode::None,
            ..Default::default()
        };
        let server = tokio::spawn(async move {
            for name in ["test", "candidate_1"] {
                for luna in [true, false] {
                    let (socket, _) = listener.accept().await.unwrap();
                    let handle = service_fn(
                        move |request: hyper::Request<hyper::body::Incoming>| async move {
                            assert_eq!(request.uri().path(), "/v1/decisions");
                            assert!(!request.headers().contains_key("authorization"));
                            let bytes = request.into_body().collect().await.unwrap().to_bytes();
                            let body: Value = serde_json::from_slice(&bytes).unwrap();
                            let (status, reply) = if luna {
                                assert_eq!(body["questions"][0]["type"], "predicate");
                                assert!(body["input"].is_string());
                                if name == "test" {
                                    (
                                        400,
                                        json!({"error":{"code":"extra_forbidden","param":"input"}}),
                                    )
                                } else {
                                    (
                                        422,
                                        json!({"detail":[{"type":"missing","loc":["body","state"],"input":"x".repeat(800)}]}),
                                    )
                                }
                            } else {
                                assert_eq!(body["questions"][name]["type"], "noul");
                                assert!(body["state"].is_string());
                                assert!(body.get("input").is_none());
                                (200, json!({"answers":{(name):{"type":"noul","noul":0.75}}}))
                            };
                            Ok::<_, std::convert::Infallible>(
                                Response::builder()
                                    .status(status)
                                    .body(Full::new(Bytes::from(reply.to_string())))
                                    .unwrap(),
                            )
                        },
                    );
                    hyper::server::conn::http1::Builder::new()
                        .keep_alive(false)
                        .serve_connection(hyper_util::rt::TokioIo::new(socket), handle)
                        .await
                        .unwrap();
                }
            }
        });
        let client = Client::new();
        test_connection(&client, "jev", &config, "stale-key", 5)
            .await
            .unwrap();
        let scored = score(
            &client,
            &config,
            "stale-key",
            "query",
            vec![candidate(1, "evidence".into())],
            &[],
            5,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(scored[0].score, 0.75);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn fallback_body_shares_the_original_deadline() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let config = ModelConfig {
            url: format!("http://{}/v1/decisions", listener.local_addr().unwrap()),
            ..Default::default()
        };
        let server = tokio::spawn(async move {
            for status in ["400 Bad Request", "200 OK"] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(socket.read_u8().await.unwrap());
                }
                let length: usize = String::from_utf8(request)
                    .unwrap()
                    .to_ascii_lowercase()
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .unwrap()
                    .parse()
                    .unwrap();
                socket.read_exact(&mut vec![0; length]).await.unwrap();
                let headers =
                    format!("HTTP/1.1 {status}\r\nContent-Length: 17\r\nConnection: close\r\n\r\n");
                socket.write_all(headers.as_bytes()).await.unwrap();
                if status == "200 OK" {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    return;
                }
                socket.write_all(b"state is required").await.unwrap();
            }
        });
        let runtime = RuntimeSettings {
            retry_total_secs: 1,
            ..Default::default()
        };
        let payload = json!({"questions":{}, "state":"test"});
        let error = Endpoint::new(&config)
            .request(
                &Client::new(),
                "",
                &payload,
                5,
                &runtime,
                &CancellationToken::new(),
            )
            .await
            .unwrap_err();
        assert!(
            error.to_string().contains("模型请求超过总时间限制"),
            "{error}"
        );
        server.await.unwrap();
    }

    #[test]
    fn missing_rejected_and_invalid_decisions_do_not_become_zero_scores() {
        let request = json!({"questions":{"test":{}}});
        let valid = json!({"type":"predicate","name":"test","probability":0.0});
        assert_eq!(
            systemone_response(json!({"answers":[valid.clone()]}), &request).unwrap(),
            json!({"answers":{"test":{"type":"noul","noul":0.0}}})
        );
        for answers in [
            json!([]),
            json!([{"type":"refusal","name":"test"}]),
            json!([{"type":"predicate","name":"test","probability":1.1}]),
            json!([{"type":"predicate","name":"different","probability":0.5}]),
            json!([valid.clone(), valid]),
        ] {
            assert!(systemone_response(json!({"answers":answers}), &request).is_err());
        }
    }
}
