use super::*;
use reqwest::{blocking::Client, Method};
use std::io::Read;
use std::time::Duration;

pub(super) enum Endpoint {
    Create,
    Manage(i64),
    RecoverInfo,
    Close(i64),
    Join,
    Leave,
    Sync,
    Commit(i64),
}

pub(super) struct Relay {
    client: Client,
    origin: String,
}
impl Relay {
    pub fn open(origin: &str) -> Result<Self> {
        let url = reqwest::Url::parse(origin)?;
        ensure!(
            origin == "https://sag.wiki"
                || cfg!(debug_assertions)
                    && url.scheme() == "http"
                    && url.host_str() == Some("127.0.0.1")
                    && url.origin().ascii_serialization() == origin,
            "invalid_relay"
        );
        let client = Client::builder()
            .timeout(Duration::from_secs(45))
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            client,
            origin: origin.into(),
        })
    }
    pub fn call(
        &self,
        sid: &str,
        device: &Device,
        admin: Option<&[u8; 32]>,
        endpoint: Endpoint,
        op: &str,
        body: Value,
    ) -> Result<Value> {
        let (method, route, version) = match endpoint {
            Endpoint::Create => ("POST", "create", None),
            Endpoint::Manage(acl) => ("PATCH", "create", Some(acl)),
            Endpoint::RecoverInfo => ("PATCH", "create", None),
            Endpoint::Close(acl) => ("DELETE", "create", Some(acl)),
            Endpoint::Join => ("POST", "join", None),
            Endpoint::Leave => ("DELETE", "join", None),
            Endpoint::Sync => ("POST", "sync", None),
            Endpoint::Commit(head) => ("POST", "sync", Some(head)),
        };
        let revision = version.map(|v| v.to_string()).unwrap_or_default();
        let revision = revision.as_str();
        let data = serde_json::to_vec(&body)?;
        let url = format!("/api/sync/{route}");
        let signer = public(&device.seed);
        let mut retries = 0;
        loop {
            let now = now().to_string();
            let nonce = id()?;
            let fingerprint = digest(&data);
            let fields = [
                method,
                &url,
                sid,
                &signer,
                &now,
                &nonce,
                op,
                revision,
                &fingerprint,
            ];
            let mut req = self
                .client
                .request(
                    Method::from_bytes(method.as_bytes())?,
                    format!("{}{url}", self.origin),
                )
                .header("Content-Type", "application/json")
                .header("X-Sag-Protocol", "1")
                .header("X-Sag-Space", sid)
                .header("X-Sag-Device", signer.as_str())
                .header("X-Sag-Time", now.as_str())
                .header("X-Sag-Nonce", nonce.as_str())
                .header("Idempotency-Key", op)
                .header("If-Match", revision)
                .header("X-Sag-Signature", signature(&device.seed, &fields));
            if let Some(key) = admin {
                req = req.header("X-Sag-Admin", signature(key, &fields))
            }
            let response = req
                .body(data.clone())
                .send()
                .map_err(|_| anyhow!("relay_offline"))?;
            let status = response.status();
            if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                if let Some(delay) = response.headers().get("Retry-After") {
                    let delay = delay.to_str()?.parse::<u64>()?;
                    ensure!(delay <= 60 && retries < 2, "rate_limited");
                    retries += 1;
                    drop(response);
                    std::thread::sleep(Duration::from_secs(delay.max(1)));
                    continue;
                }
            }
            let mut bytes = Vec::new();
            response
                .take(8 << 20)
                .read_to_end(&mut bytes)
                .map_err(|_| anyhow!("relay_offline"))?;
            let output: Value =
                serde_json::from_slice(&bytes).map_err(|_| anyhow!("relay_response"))?;
            if !status.is_success() {
                let code = output["error"]
                    .as_str()
                    .filter(|s| {
                        s.len() < 64 && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                    })
                    .unwrap_or("relay_response");
                bail!("{code}")
            }
            return Ok(output);
        }
    }
}
