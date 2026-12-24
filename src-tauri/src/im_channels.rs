//! IM 渠道接入面板后端（波次三十六：三端接入 GUI 化）。
//!
//! 面板不复制内核协议逻辑：
//! - 配置写入 `<work_dir>/data/channels.json`（与内核 `integrations/im/config.ts` 同 schema）；
//! - 接收进程为子进程 `ceobuddy.exe channels serve --channel <c>`，stdout 事件经 Tauri
//!   event `ceobuddy://im-message` / `ceobuddy://im-receiver-status` 推给前端；
//! - 「扫码」不存在：飞书填 App ID/Secret 即建长连接；企微/钉钉另填回调 Token/EncodingAESKey。

use std::{
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
};
use serde_json::{json, Value};
use tauri::State;

use crate::{error, AppState, CommandResult};

const EVENT_MESSAGE: &str = "ceobuddy://im-message";
const EVENT_STATUS: &str = "ceobuddy://im-receiver-status";

/** 各端允许落盘的字段（与内核 ALLOWED_FIELDS 对齐） */
fn allowed_fields(channel: &str) -> &'static [&'static str] {
    match channel {
        "feishu" => &["appId", "appSecret", "baseUrl"],
        "wecom" => &["corpid", "corpsecret", "agentid", "callbackToken", "aesKey"],
        _ => &["webhook", "appSecret", "aesKey"],
    }
}

fn channels_file(work_dir: &std::path::Path) -> PathBuf {
    work_dir.join("data").join("channels.json")
}

fn load_channels(path: &std::path::Path) -> (Value, Option<String>) {
    match fs::read_to_string(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (json!({}), None),
        Err(error) => (Value::Null, Some(error.to_string())),
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(value) => (value, None),
            Err(error) => (Value::Null, Some(error.to_string())),
        },
    }
}

fn save_channels(path: &std::path::Path, config: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(error)?;
    }
    fs::write(
        path,
        format!("{}\n", serde_json::to_string_pretty(config).map_err(error)?),
    )
    .map_err(error)
}

fn str_field<'a>(entry: &'a Value, key: &str) -> Option<&'a str> {
    entry
        .get(key)
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn mask(value: &str) -> String {
    let length = value.chars().count();
    if length <= 8 {
        return "*".repeat(length);
    }
    let head: String = value.chars().take(4).collect();
    let tail: String = value.chars().skip(length - 4).collect();
    format!("{}{}{}", head, "*".repeat((length - 8).min(12)), tail)
}

/** 去掉完整密钥的脱敏视图（与内核 describeChannelsConfig 同形状） */
pub fn describe(config: &Value) -> Value {
    let feishu = config.get("feishu");
    let wecom = config.get("wecom");
    let dingtalk = config.get("dingtalk");
    let feishu_app = feishu.and_then(|entry| str_field(entry, "appId"));
    let feishu_secret = feishu.and_then(|entry| str_field(entry, "appSecret"));
    let wecom_corpid = wecom.and_then(|entry| str_field(entry, "corpid"));
    let wecom_secret = wecom.and_then(|entry| str_field(entry, "corpsecret"));
    let wecom_agent = wecom.and_then(|entry| str_field(entry, "agentid"));
    let wecom_token = wecom.and_then(|entry| str_field(entry, "callbackToken"));
    let wecom_aes = wecom.and_then(|entry| str_field(entry, "aesKey"));
    let ding_webhook = dingtalk.and_then(|entry| str_field(entry, "webhook"));
    let ding_secret = dingtalk.and_then(|entry| str_field(entry, "appSecret"));
    let ding_aes = dingtalk.and_then(|entry| str_field(entry, "aesKey"));
    json!({
        "feishu": {
            "configured": feishu_app.is_some() && feishu_secret.is_some(),
            "appId": feishu_app.map(mask),
            "appSecret": feishu_secret.map(mask),
            "baseUrl": feishu.and_then(|entry| str_field(entry, "baseUrl")),
            "receive": if feishu_app.is_some() && feishu_secret.is_some() { "long-connection" } else { "missing" },
        },
        "wecom": {
            "configured": wecom_corpid.is_some() && wecom_secret.is_some() && wecom_agent.is_some(),
            "corpid": wecom_corpid.map(mask),
            "corpsecret": wecom_secret.map(mask),
            "agentid": wecom_agent,
            "callbackToken": wecom_token.map(mask),
            "aesKey": wecom_aes.map(mask),
            "receive": if wecom_token.is_some() && wecom_aes.is_some() { "callback" } else { "missing" },
        },
        "dingtalk": {
            "configured": ding_webhook.is_some() || (ding_secret.is_some() && ding_aes.is_some()),
            "webhook": ding_webhook.map(|value| format!("{}…", value.chars().take(36).collect::<String>())),
            "appSecret": ding_secret.map(mask),
            "aesKey": ding_aes.map(mask),
            "receive": if ding_secret.is_some() && ding_aes.is_some() { "callback" } else { "missing" },
        },
    })
}

fn env_trimmed(key: &str) -> Option<String> {
    std::env::var(key).ok().map(|value| value.trim().to_string()).filter(|value| !value.is_empty())
}

fn env_state() -> Value {
    json!({
        "feishu": env_trimmed("CEOBUDDY_FEISHU_APP_ID").is_some()
            && env_trimmed("CEOBUDDY_FEISHU_APP_SECRET").is_some(),
        "wecom": env_trimmed("CEOBUDDY_WECOM_CORPID").is_some()
            && env_trimmed("CEOBUDDY_WECOM_CORPSECRET").is_some()
            && env_trimmed("CEOBUDDY_WECOM_AGENTID").is_some(),
        "dingtalk": env_trimmed("CEOBUDDY_DINGTALK_WEBHOOK").is_some(),
    })
}

/** 该端是否具备「可启动接收」条件：env 或文件凭证齐备（与内核 channels serve 校验一致） */
fn channel_ready(channel: &str, config: &Value) -> bool {
    match channel {
        "feishu" => {
            (env_trimmed("CEOBUDDY_FEISHU_APP_ID").is_some()
                && env_trimmed("CEOBUDDY_FEISHU_APP_SECRET").is_some())
                || (str_field(config.get("feishu").unwrap_or(&Value::Null), "appId").is_some()
                    && str_field(config.get("feishu").unwrap_or(&Value::Null), "appSecret").is_some())
        }
        "wecom" => {
            let file_ready = ["corpid", "corpsecret", "agentid", "callbackToken", "aesKey"]
                .iter()
                .all(|field| str_field(config.get("wecom").unwrap_or(&Value::Null), field).is_some());
            (env_trimmed("CEOBUDDY_WECOM_CORPID").is_some()
                && env_trimmed("CEOBUDDY_WECOM_CORPSECRET").is_some()
                && env_trimmed("CEOBUDDY_WECOM_AGENTID").is_some()
                && env_trimmed("CEOBUDDY_CALLBACK_TOKEN").is_some()
                && env_trimmed("CEOBUDDY_CALLBACK_AES_KEY").is_some())
                || file_ready
        }
        _ => {
            let entry = config.get("dingtalk").unwrap_or(&Value::Null);
            str_field(entry, "appSecret").is_some() && str_field(entry, "aesKey").is_some()
        }
    }
}

/// 面板状态：配置文件位置、脱敏视图、env 覆盖、当前运行中的接收进程
#[tauri::command]
pub fn im_channels_status(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<Value> {
    let work_dir = crate::ceobuddy::resolve_work_dir(&app)?;
    let path = channels_file(&work_dir);
    let (config, file_error) = load_channels(&path);
    let running: Vec<String> = state.im_receivers.lock().unwrap().keys().cloned().collect();
    Ok(json!({
        "configFile": path.display().to_string(),
        "fileError": file_error,
        "describe": if config.is_object() { describe(&config) } else { describe(&json!({})) },
        "env": env_state(),
        "running": running,
    }))
}

/// 保存单端配置（整端替换；未提交字段视为清空），返回脱敏视图
#[tauri::command]
pub fn im_channel_save(
    channel: String,
    config: Value,
    app: tauri::AppHandle,
) -> CommandResult<Value> {
    if !matches!(channel.as_str(), "feishu" | "wecom" | "dingtalk") {
        return Err(format!("未知渠道 {channel}（支持 feishu | wecom | dingtalk）"));
    }
    let work_dir = crate::ceobuddy::resolve_work_dir(&app)?;
    let path = channels_file(&work_dir);
    let (mut root, _) = load_channels(&path);
    if !root.is_object() {
        root = json!({});
    }
    let mut entry = json!({});
    if let Some(source) = config.as_object() {
        for field in allowed_fields(&channel) {
            if let Some(value) = source.get(*field).and_then(|value| value.as_str()) {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    entry[*field] = json!(trimmed);
                }
            }
        }
    }
    let empty = entry.as_object().map(|object| object.is_empty()).unwrap_or(true);
    let root_object = root.as_object_mut().unwrap();
    if empty {
        root_object.remove(&channel);
    } else {
        root_object.insert(channel.clone(), entry);
    }
    save_channels(&path, &root)?;
    Ok(json!({ "saved": channel, "describe": describe(&root) }))
}

/// 启动接收子进程（飞书长连接 / 企微·钉钉加密回调），事件经 Tauri event 推送
#[tauri::command]
pub fn im_channel_start(
    channel: String,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<Value> {
    if !matches!(channel.as_str(), "feishu" | "wecom" | "dingtalk") {
        return Err(format!("未知渠道 {channel}（支持 feishu | wecom | dingtalk）"));
    }
    if state.im_receivers.lock().unwrap().contains_key(&channel) {
        return Err(format!("{channel} 接收已在运行"));
    }
    let exe = crate::ceobuddy::resolve_kernel_exe(&app)?;
    if !exe.is_file() {
        return Err(format!("未找到 CEOBuddy 内核（{}）", exe.display()));
    }
    let work_dir = crate::ceobuddy::resolve_work_dir(&app)?;
    let (config, file_error) = load_channels(&channels_file(&work_dir));
    if let Some(error) = file_error {
        return Err(format!("配置文件损坏，无法启动接收：{error}"));
    }
    if !channel_ready(&channel, &config) {
        return Err(format!(
            "{channel} 凭证尚不完整，请先在面板填写并保存（接收还需回调 Token 与 EncodingAESKey）"
        ));
    }

    let mut command = Command::new(exe);
    command
        .arg("channels")
        .arg("serve")
        .arg("--channel")
        .arg(&channel)
        .current_dir(&work_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("无法启动 {channel} 接收进程：{error:#}"))?;
    let stdout = child.stdout.take().ok_or("无法接管接收进程 stdout")?;
    let stderr = child.stderr.take().ok_or("无法接管接收进程 stderr")?;
    state
        .im_receivers
        .lock()
        .unwrap()
        .insert(channel.clone(), Arc::new(Mutex::new(child)));

    // stderr 落盘，release 无控制台时排障取用
    let log_path = work_dir.join(format!("im-receiver-{channel}.log"));
    std::thread::spawn(move || {
        let Ok(file) = OpenOptions::new().create(true).append(true).open(&log_path) else {
            return;
        };
        let mut file = std::io::BufWriter::new(file);
        for line in BufReader::new(stderr).lines().flatten() {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        }
    });

    // stdout 事件转发：{"im":...} 消息事件；{listening/error} 生命周期事件
    let emit_app = app.clone();
    let receivers = Arc::clone(&state.im_receivers);
    let thread_channel = channel.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().flatten() {
            let text = line.trim();
            if text.is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(text) else {
                continue;
            };
            if let Some(message) = value.get("im") {
                crate::emit(&emit_app, EVENT_MESSAGE, message.clone());
            }
            let lifecycle = value.get("listening").is_some() || value.get("error").is_some();
            if lifecycle {
                let failed = value.get("error").is_some();
                crate::emit(
                    &emit_app,
                    EVENT_STATUS,
                    json!({
                        "channel": thread_channel.clone(),
                        "ok": !failed,
                        "listening": value.get("listening").cloned().unwrap_or(Value::Bool(false)),
                        "mode": value.get("mode").cloned(),
                        "url": value.get("url").cloned(),
                        "error": value.get("error").cloned(),
                        "hint": value.get("hint").cloned(),
                    }),
                );
                if failed {
                    receivers.lock().unwrap().remove(&thread_channel);
                    return;
                }
            }
        }
        // 进程结束（stdout EOF）：摘除并通知前端
        receivers.lock().unwrap().remove(&thread_channel);
        crate::emit(
            &emit_app,
            EVENT_STATUS,
            json!({
                "channel": thread_channel.clone(),
                "ok": false,
                "listening": false,
                "error": "接收进程已退出",
            }),
        );
    });

    Ok(json!({ "started": channel }))
}

/// 停止接收子进程；未在运行时返回 wasRunning=false（幂等，不报错）
#[tauri::command]
pub fn im_channel_stop(
    channel: String,
    state: State<'_, Arc<AppState>>,
) -> CommandResult<Value> {
    let receiver = state.im_receivers.lock().unwrap().remove(&channel);
    let Some(receiver) = receiver else {
        return Ok(json!({ "stopped": channel, "wasRunning": false }));
    };
    if let Ok(mut child) = receiver.lock() {
        let _ = child.kill();
        let _ = child.wait();
    }
    Ok(json!({ "stopped": channel, "wasRunning": true }))
}

/// 应用退出时终止全部接收子进程
pub fn shutdown<R: tauri::Runtime>(state: &AppState<R>) {
    let receivers: Vec<_> = state.im_receivers.lock().unwrap().drain().collect();
    for (_, receiver) in receivers {
        if let Ok(mut child) = receiver.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
