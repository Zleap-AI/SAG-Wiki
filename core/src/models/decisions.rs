use super::{cancelled, endpoint, request_with_runtime_status, RequestError};
use crate::types::{JevMapping, JevScoring, ModelConfig};
use anyhow::{ensure, Context, Result};
use reqwest::{Client, Url};
use sag_protocol::runtime::RuntimeSettings;
use serde_json::{json, Value};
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
    mapping: Option<JevMapping>,
    headers: Option<BTreeMap<String, String>>,
}

impl Endpoint {
    pub(super) fn new(config: &ModelConfig) -> Self {
        let url = endpoint(config, true);
        let openai = Url::parse(&url).is_ok_and(|url| url.path().trim_end_matches('/').ends_with("/v1/decisions"));
        Self {
            url,
            openai,
            mapping: config.jev_mapping.clone(),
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

fn probability(value: &Value) -> Result<f64> {
    value
        .as_f64()
        .filter(|v| (0.0..=1.0).contains(v))
        .context("Jev 返回了无效分数")
}

fn option_score(keys: &Value, probabilities: &Value, target: &Value) -> Result<f64> {
    let keys = keys.as_array().context("Jev 返回的选项概率无效")?;
    let values = probabilities.as_array().context("Jev 返回的选项概率无效")?;
    ensure!(
        keys.len() == values.len() && !keys.is_empty(),
        "Jev 返回的选项概率无效"
    );
    let mut seen = std::collections::HashSet::new();
    let mut result = None;
    for (key, value) in keys.iter().zip(values) {
        ensure!(
            matches!(key, Value::String(_) | Value::Bool(_) | Value::Number(_)) && seen.insert(key),
            "Jev 返回的选项概率无效"
        );
        let score = probability(value)?;
        if key == target {
            result = Some(score);
        }
    }
    result.context("Jev 缺少目标选项")
}

impl Endpoint {
    // Request format depends on the URL. Decode the actual reply, including protocol retries.
    pub(super) fn scores(&self, data: &Value, request: &Value) -> Result<BTreeMap<String, f64>> {
        let expected = request["questions"].as_object().unwrap();
        let mut scores = BTreeMap::new();
        if let (None, Some(answers)) = (&self.mapping, data["answers"].as_object()) {
            ensure!(answers.len() == expected.len(), "Jev 返回的候选数量不完整");
            for id in expected.keys() {
                let a = answers.get(id).context("Jev 缺少候选评分")?;
                // Older connection probes omit type. Retrieval always requires it.
                ensure!(
                    a["type"] == "noul" || (id == "test" && a.get("type").is_none()),
                    "Jev 返回的评分类型不正确"
                );
                scores.insert(id.clone(), probability(&a["noul"])?);
            }
            return Ok(scores);
        }
        let rows = match &self.mapping {
            Some(mapping) => data.pointer(&mapping.list).and_then(Value::as_array),
            None => data["answers"].as_array().or_else(|| data["results"].as_array()),
        }
        .context("Jev 没有返回 answers")?;
        ensure!(rows.len() == expected.len(), "Jev 返回的候选数量不完整");
        for row in rows {
            let (id, score) = if let Some(mapping) = &self.mapping {
                let id = row.pointer(&mapping.id).and_then(Value::as_str);
                let value = row.pointer(&mapping.value).context("Jev 缺少候选评分")?;
                let score = match &mapping.scoring {
                    JevScoring::Score => probability(value)?,
                    JevScoring::Boolean => f64::from(value.as_bool().context("Jev 返回的评分类型不正确")?),
                    JevScoring::Options { keys, target } => {
                        ensure!(keys != &mapping.value, "Jev 返回的选项概率无效");
                        option_score(row.pointer(keys).context("Jev 缺少目标选项")?, value, target)?
                    }
                };
                (id, score)
            } else if data["answers"].is_array() {
                ensure!(row["type"] != "refusal", "OpenAI Decisions 拒绝了评分");
                ensure!(
                    row["type"] == "predicate",
                    "OpenAI Decisions 返回了错误的评分类型"
                );
                (row["name"].as_str(), probability(&row["probability"])?)
            } else {
                ensure!(row["kind"] == "noul", "Jev 返回的评分类型不正确");
                let answer = &row["answer"];
                (
                    row["question_id"].as_str(),
                    option_score(
                        &answer["option_keys"],
                        &answer["probabilities"],
                        &Value::Bool(true),
                    )?,
                )
            };
            let id = id
                .filter(|id| expected.contains_key(*id))
                .context("Jev 缺少候选评分")?;
            ensure!(
                scores.insert(id.to_owned(), score).is_none(),
                "Jev 返回了重复评分"
            );
        }
        Ok(scores)
    }
}

// Only send fields useful for mapping the test question. Never forward a raw
// provider response (it can contain echoed headers, diagnostics and prompts).
pub(super) fn mapping_sample(data: &Value) -> Option<BTreeMap<String, Value>> {
    fn fields(
        value: &Value,
        id: &mut bool,
        score: &mut bool,
        arrays: &mut BTreeMap<usize, (bool, bool)>,
    ) -> Option<Value> {
        match value {
            Value::Object(object) => {
                let kept: serde_json::Map<_, _> = object
                    .iter()
                    .filter_map(|(key, v)| {
                        if sensitive(key) {
                            return None;
                        }
                        fields(v, id, score, arrays).map(|field| (key.clone(), field))
                    })
                    .collect();
                (!kept.is_empty()).then_some(Value::Object(kept))
            }
            Value::Array(values)
                if (2..=64).contains(&values.len())
                    && values.iter().all(|v| {
                        v.is_number()
                            || v.is_boolean()
                            || v.as_str().is_some_and(|label| {
                                label.len() <= 32
                                    && label.chars().all(|c| c.is_alphanumeric() || " _-".contains(c))
                            })
                    }) =>
            {
                // An option score requires two distinct arrays with matching lengths.
                let keys = values.iter().collect::<std::collections::HashSet<_>>().len() == values.len();
                let probabilities = values.iter().all(|v| probability(v).is_ok());
                let (has_keys, has_probs) = arrays.entry(values.len()).or_default();
                *score |= (keys && *has_probs) || (probabilities && *has_keys);
                *has_keys |= keys;
                *has_probs |= probabilities;
                Some(value.clone())
            }
            _ if value == "test" => {
                *id = true;
                Some(value.clone())
            }
            _ if value.is_boolean() || value.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n)) => {
                *score = true;
                Some(value.clone())
            }
            _ => None,
        }
    }
    fn sensitive(key: &str) -> bool {
        let name = key.to_ascii_lowercase().replace(['-', '_'], "");
        key.len() > 128
            || [
                "authorization",
                "cookie",
                "token",
                "apikey",
                "secret",
                "password",
                "headers",
                "credentials",
            ]
            .iter()
            .any(|part| name.contains(part))
    }
    fn collect(value: &Value, path: &str, lists: &mut BTreeMap<String, Value>) {
        if let Some(object) = value.as_object() {
            for (key, inner) in object {
                if !sensitive(key) {
                    let key = key.replace('~', "~0").replace('/', "~1");
                    collect(inner, &format!("{path}/{key}"), lists);
                }
            }
        } else if let Some([row]) = value.as_array().map(Vec::as_slice) {
            let (mut id, mut score) = (false, false);
            if let Some(sample) = fields(row, &mut id, &mut score, &mut BTreeMap::new()) {
                if id && score {
                    lists.insert(path.to_owned(), sample);
                }
            }
        }
    }
    let mut lists = BTreeMap::new();
    collect(data, "", &mut lists);
    (!lists.is_empty()).then_some(lists)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        score, test_connection, tests::candidate,
        transport_tests::{http, servers},
    };

    #[test]
    fn incomplete_responses_do_not_offer_an_empty_mapping_editor() {
        for data in [
            json!([{"q":"test","p":[0.1,0.9]}]),
            json!([{"q":"test","labels":[true,true],"p":[0.1,0.9]}]),
            json!([{"q":"test","labels":[true,false],"p":[0.1,0.2,0.7]}]),
            json!([{"q":"test","secret":{"score":0.9}}]),
            json!({"items":[{"id":"other","score":0.9}]}),
        ] {
            assert!(mapping_sample(&data).is_none());
        }
    }

    #[tokio::test]
    async fn local_noul_matches_boolean_keys_and_question_ids_in_any_order() {
        let test = r#"{"results":[{"question_id":"test","kind":"noul","answer":{"option_keys":[false,true],"probabilities":[0.0409,0.9591]}}]}"#;
        let batch = r#"{"results":[
            {"question_id":"candidate_2","kind":"noul","answer":{"option_keys":[true,false],"probabilities":[0.11,0.89]}},
            {"question_id":"candidate_1","kind":"noul","answer":{"option_keys":[false,true],"probabilities":[0.0409,0.9591]}}
        ]}"#;
        let config = ModelConfig {
            url: servers(vec![
                http("application/json", test),
                http("application/json", batch),
            ]),
            use_full_url: true,
            ..Default::default()
        };
        let client = Client::new();
        assert_eq!(
            test_connection(&client, "jev", &config, "", 5).await.unwrap(),
            "连接成功"
        );
        let scored = score(
            &client,
            &config,
            "",
            "query",
            vec![candidate(1, "one".into()), candidate(2, "two".into())],
            &[],
            5,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!([scored[0].score, scored[1].score], [0.9591, 0.11]);
    }

    #[tokio::test]
    async fn custom_mapping_previews_only_scoring_fields_and_is_used_for_retrieval() {
        let sample = r#"{"data":{"items":[{"q":"test","detail":{"classes":["no","yes"],"p":[0.1,0.9]},"api_key":"hidden","text":"private","headers":{"nested":true}}]}}"#;
        let batch =
            r#"{"data":{"items":[{"q":"candidate_1","detail":{"classes":["yes","no"],"p":[0.24,0.76]}}]}}"#;
        let mut config = ModelConfig {
            url: servers(vec![
                http("application/json", sample),
                http("application/json", sample),
                http("application/json", batch),
            ]),
            ..Default::default()
        };
        let client = Client::new();
        assert_eq!(
            test_connection(&client, "jev", &config, "", 5).await.unwrap(),
            json!({
                "jev_sample":{"/data/items":{"q":"test","detail":{"classes":["no","yes"],"p":[0.1,0.9]}}}
            })
        );
        config.jev_mapping=Some(serde_json::from_value(json!({
            "list":"/data/items","id":"/q","mode":"options","keys":"/detail/classes","value":"/detail/p","target":"yes"
        })).unwrap());
        assert_eq!(
            test_connection(&client, "jev", &config, "", 5).await.unwrap(),
            "连接成功"
        );
        let scored = score(
            &client,
            &config,
            "",
            "query",
            vec![candidate(1, "one".into())],
            &[],
            5,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(scored[0].score, 0.24);
    }

    #[test]
    fn mapped_scores_require_complete_ids_and_valid_values() {
        let request = json!({"questions":{"a":{},"b":{}}});
        for (mode, first, second, expected) in [
            ("score", json!(0.33), json!(0), 0.33),
            ("boolean", json!(true), json!(false), 1.0),
        ] {
            let config: ModelConfig = serde_json::from_value(json!({"jev_mapping":{
                "list":"","id":"/key","mode":mode,"value":"/r~1s/~0score"
            }}))
            .unwrap();
            let endpoint = Endpoint::new(&config);
            let row = |k: &str, v: Value| json!({"key":k,"r/s":{"~score":v}});
            let a = row("a", first);
            let b = row("b", second);
            let result = endpoint.scores(&json!([b, a]), &request).unwrap();
            assert_eq!(result["a"], expected);
            assert_eq!(result["b"], 0.0);
            for invalid in [
                json!([a]),
                json!([a, a]),
                json!([a, row("c", json!(0))]),
                json!([a, row("b", json!(1.2))]),
                json!([a, row("b", json!("true"))]),
            ] {
                assert!(endpoint.scores(&invalid, &request).is_err());
            }
        }
        for (keys, values) in [
            (json!([true, true]), json!([0.1, 0.9])),
            (json!([false, true]), json!([0.5])),
            (json!([false, "true"]), json!([0.1, 0.9])),
            (json!([false, true]), json!([-0.2, 0.8])),
        ] {
            assert!(option_score(&keys, &values, &Value::Bool(true)).is_err());
        }
    }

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
        let endpoint = Endpoint::new(&ModelConfig::default());
        assert_eq!(endpoint.scores(&json!({"answers":[valid.clone()]}), &request).unwrap()["test"], 0.0);
        for answers in [
            json!([]),
            json!([{"type":"refusal","name":"test"}]),
            json!([{"type":"predicate","name":"test","probability":1.1}]),
            json!([{"type":"predicate","name":"different","probability":0.5}]),
            json!([valid.clone(), valid]),
        ] {
            assert!(endpoint.scores(&json!({"answers":answers}), &request).is_err());
        }
    }
}
