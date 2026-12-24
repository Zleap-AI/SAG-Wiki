use crate::{
    cli_service,
    service::{EventSink, Service},
};
use anyhow::{bail, Context, Result};
use sag_client::wire::{self, Incoming};
use sag_protocol::*;
use std::{
    collections::HashMap,
    io::Write,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::BufReader,
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    task::JoinSet,
};
use tokio_util::sync::CancellationToken;

pub async fn run(data: PathBuf) -> Result<()> {
    run_until(data, CancellationToken::new()).await
}
pub async fn run_until(data: PathBuf, shutdown: CancellationToken) -> Result<()> {
    std::fs::create_dir_all(&data)?;
    let _instance = cli_service::lock_instance(&data)?;
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let service = Service::open(data.clone())?;
    service.api.restore(&service).await;
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let endpoint = Endpoint {
        protocol_version: VERSION,
        port: listener.local_addr()?.port(),
        pid: std::process::id(),
        token: token.clone(),
    };
    let mut file = tempfile::NamedTempFile::new_in(&data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(windows)]
    windows_permissions::protect(file.path()).context("无法保护 SAG 服务连接记录")?;
    file.write_all(&serde_json::to_vec(&endpoint)?)?;
    let target = data.join("sag-service.json");
    if let Err(error) = file.persist(&target) {
        let tempfile::PersistError { error, file } = error;
        let temporary = file.path().to_path_buf();
        let cleanup = file.close();
        return Err(error).with_context(|| format!(
            "无法保存 SAG 服务连接记录 {}（临时文件 {}，清理{}）",
            target.display(), temporary.display(),
            cleanup.map(|_| "成功".to_owned()).unwrap_or_else(|e| format!("失败：{e}"))
        ));
    }
    let requests = service.requests.clone();
    let online_scheduler = tokio::spawn(crate::online_import::schedule(service.clone()));
    let connections = Arc::new(Semaphore::new(64));
    let mut clients = JoinSet::new();
    let scheduler_service = service.clone();
    let scheduler = tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;
                _ = scheduler_service.stop.cancelled() => break Ok::<(), tokio::task::JoinError>(()),
                _ = interval.tick() => {
                    let service = scheduler_service.clone();
                    tokio::task::spawn_blocking(move || {
                        if let Err(error) = crate::scheduled::tick(&service, &tokio::runtime::Handle::current()) {
                            eprintln!("定时任务：{error:#}");
                        }
                        service.run_chat_import_schedules();
                        if !service.stop.is_cancelled() {
                            if let Err(error) = crate::agent_artifacts::run_scheduled(&service) {
                                eprintln!("Agent 产物：{error:#}");
                            }
                        }
                    }).await?;
                }
            }
        }
    });
    loop {
        tokio::select! {
            _=shutdown.cancelled()=>{service.stop.cancel();break;},
            _=service.stop.cancelled()=>break,
            accepted=listener.accept()=>{
                let (stream,_)=accepted?;
                let Ok(permit)=connections.clone().try_acquire_owned() else {continue};
                let service=service.clone();let token=token.clone();let requests=requests.clone();
                clients.spawn(async move {
                    let _permit=permit;
                    if let Err(error)=serve(stream,service,token,requests).await {eprintln!("SAG 连接结束：{error:#}");}
                });
            }
            completed=clients.join_next(),if !clients.is_empty()=>{
                if let Some(Err(error))=completed {eprintln!("SAG 连接任务失败：{error}");}
            }
        }
    }
    while let Some(result) = clients.join_next().await {
        result.context("停止 SAG 客户端连接失败")?;
    }
    online_scheduler.await.context("停止在线数据源调度失败")?;
    let scheduler_result = scheduler.await;
    service.finish().await?;
    scheduler_result.context("定时导入任务退出失败")??;
    let path = data.join("sag-service.json");
    match std::fs::read(&path) {
        Ok(bytes) => {
            let current: Endpoint = serde_json::from_slice(&bytes)?;
            if current.pid == std::process::id() && current.token == token {
                std::fs::remove_file(path)?;
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

async fn serve(
    stream: TcpStream,
    service: Arc<Service>,
    token: String,
    requests: Arc<Semaphore>,
) -> Result<()> {
    stream.set_nodelay(true)?;
    let mut first = [0u8; 1];
    if tokio::time::timeout(Duration::from_secs(10), stream.peek(&mut first)).await?? == 0 {
        return Ok(());
    }
    if first[0].is_ascii_alphabetic() {
        return crate::skill_http::serve(stream).await;
    }
    let (read, write) = stream.into_split();
    let mut read = BufReader::new(read);
    let write = Arc::new(tokio::sync::Mutex::new(write));
    match tokio::time::timeout(Duration::from_secs(10), wire::read(&mut read))
        .await
        .context("认证超时")??
    {
        Some(Frame::Hello {
            protocol_version,
            token: provided,
        }) if protocol_version == VERSION && provided == token => {}
        _ => bail!("协议版本或访问令牌无效"),
    }
    wire::write(
        &mut *write.lock().await,
        &Frame::Welcome {
            info: service.info()?,
        },
    )
    .await?;
    let owner = uuid::Uuid::new_v4().to_string();
    let cancelled = service.stop.child_token();
    let _guard = cancelled.clone().drop_guard();
    let mut events = service.events.subscribe();
    let event_write = write.clone();
    let event_owner = owner.clone();
    let event_cancel = cancelled.clone();
    let event_task = tokio::spawn(async move {
        loop {
            let event =
                tokio::select! {_=event_cancel.cancelled()=>break,event=events.recv()=>event};
            match event {
                Ok((target, envelope))
                    if target.as_ref().is_none_or(|target| target == &event_owner) =>
                {
                    let written = tokio::select! {
                        _ = event_cancel.cancelled() => break,
                        result = async { wire::write(&mut *event_write.lock().await, &Frame::Event { envelope }).await } => result,
                    };
                    if let Err(error) = written {
                        eprintln!("SAG 事件传输失败：{error}");
                        event_cancel.cancel();
                        break;
                    }
                }
                Ok(_) => {}
                // Falling behind a burst of progress events is not fatal: keep the
                // connection and its in-flight requests, and let the client refresh.
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    eprintln!("SAG 事件流跳过 {skipped} 条");
                    let envelope = EventEnvelope { request_id: None, event: ServiceEvent::DataChanged };
                    let written = tokio::select! {
                        _ = event_cancel.cancelled() => break,
                        result = async { wire::write(&mut *event_write.lock().await, &Frame::Event { envelope }).await } => result,
                    };
                    if written.is_err() {
                        event_cancel.cancel();
                        break;
                    }
                }
                Err(error) => {
                    eprintln!("SAG 事件流结束：{error}");
                    event_cancel.cancel();
                    break;
                }
            }
        }
    });
    let running = Arc::new(Mutex::new(HashMap::<String, CancellationToken>::new()));
    let mut jobs = JoinSet::new();
    let result=async {
        'connection: loop {
            let next = wire::read_incoming(&mut read);
            tokio::pin!(next);
            let incoming = loop {
                tokio::select! {
                    _=cancelled.cancelled()=>break 'connection,
                    incoming=&mut next=>break incoming?,
                    job=jobs.join_next(),if !jobs.is_empty()=>{job.unwrap().context("SAG 请求任务失败")?;},
                }
            };
            match incoming {
                None=>break,
                // A request this build cannot decode is answered, not fatal: a newer
                // client may use fields or variants this service has never seen, and
                // dropping the connection would also fail every in-flight request.
                Some(Incoming::Unknown{id,reason})=>{
                    eprintln!("SAG 收到无法识别的消息：{reason}");
                    if let Some(id)=id {
                        // Never emit an error response with an id already owned by a
                        // live in-flight request on this connection.
                        if !running.lock().unwrap().contains_key(&id) {
                            let written=tokio::select! {
                                _=cancelled.cancelled()=>break 'connection,
                                result=async {wire::write(&mut *write.lock().await,&Frame::Response{id,result:Err(format!("当前服务无法识别该请求：{reason}"))}).await}=>result,
                            };
                            if let Err(error)=written {eprintln!("SAG 响应传输失败：{error}");break 'connection;}
                        }
                    }
                }
                Some(Incoming::Frame(frame))=>match frame {
                Frame::Cancel{id}=>{if let Some(token)=running.lock().unwrap().get(&id){token.cancel();}},
                Frame::Request{id,operation}=>{
                    if running.lock().unwrap().contains_key(&id){bail!("请求 ID 重复")}
                    if jobs.len()>=32 {bail!("单个客户端请求数量超过上限")}
                    let cancel=cancelled.child_token();
                    running.lock().unwrap().insert(id.clone(),cancel.clone());
                    let service=service.clone();let write=write.clone();let running=running.clone();let requests=requests.clone();let connection_cancel=cancelled.clone();
                    let sink=EventSink{owner:owner.clone(),request_id:Some(id.clone()),cancel:cancel.clone(),bus:service.events.clone()};
                    jobs.spawn(async move {
                        let costly=matches!(&operation,Operation::RunQuery{..}|Operation::ExploreGraph{..}|Operation::ExploreNeighbors{..}|Operation::Cli{command:Command::Search{..}|Command::Match(_)|Command::Find{..}|Command::Read{..},..});
                        let shutdown=matches!(operation,Operation::Shutdown);
                        let result=async {
                            let _permit=if costly {
                                Some(tokio::select!{_=cancel.cancelled()=>return Err("已停止".into()),permit=requests.acquire_owned()=>permit.map_err(|e|e.to_string())?})
                            }else{None};
                            service.handle(operation,&sink).await
                        }.await;
                        running.lock().unwrap().remove(&id);
                        let written=tokio::select! {
                            _=connection_cancel.cancelled()=>return,
                            result=async {wire::write(&mut *write.lock().await,&Frame::Response{id,result}).await}=>result,
                        };
                        if shutdown {service.stop.cancel();}
                        if let Err(error)=written {eprintln!("SAG 响应传输失败：{error}");connection_cancel.cancel();}
                    });
                }
                _=>bail!("客户端消息类型无效"),
                },
            }
        }
        Ok::<_,anyhow::Error>(())
    }.await;
    cancelled.cancel();
    while let Some(job) = jobs.join_next().await {
        job.context("清理 SAG 请求失败")?;
    }
    event_task.await.context("清理 SAG 事件任务失败")?;
    result
}

#[cfg(windows)]
#[path = "server_windows_permissions.rs"]
pub(crate) mod windows_permissions;

#[cfg(test)]
mod tests {
    use super::*;
    use sag_protocol::{Endpoint, Frame, Operation};
    use tokio::io::{AsyncWriteExt, BufReader};

    /// Reads until the response for `id` arrives; events may interleave.
    async fn response_for(read: &mut BufReader<tokio::net::tcp::OwnedReadHalf>, id: &str) -> Result<Output, String> {
        loop {
            match wire::read(read).await.unwrap() {
                Some(Frame::Response { id: found, result }) if found == id => return result,
                Some(Frame::Response { .. }) | Some(Frame::Event { .. }) => continue,
                other => panic!("unexpected frame: {}", other.is_some()),
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_undecodable_request_is_answered_and_the_connection_survives() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().to_path_buf();
        let stop = CancellationToken::new();
        let server = {
            let data = data.clone();
            let stop = stop.clone();
            tokio::spawn(async move { run_until(data, stop).await })
        };
        let endpoint: Endpoint = loop {
            if let Ok(bytes) = std::fs::read(data.join("sag-service.json")) {
                break serde_json::from_slice(&bytes).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        let stream = TcpStream::connect(("127.0.0.1", endpoint.port)).await.unwrap();
        let (read, mut write) = stream.into_split();
        let mut read = BufReader::new(read);
        wire::write(
            &mut write,
            &Frame::Hello { protocol_version: endpoint.protocol_version, token: endpoint.token.clone() },
        ).await.unwrap();
        assert!(matches!(wire::read(&mut read).await.unwrap(), Some(Frame::Welcome { .. })));

        // A newer client sends an operation this service has never heard of.
        let message = serde_json::json!({
            "frame": "request",
            "id": "future",
            "operation": {"operation": "future_operation", "payload": 1}
        }).to_string();
        let part = serde_json::json!({"data": message, "last": true}).to_string();
        write.write_all(format!("{part}\n").as_bytes()).await.unwrap();
        let error = match response_for(&mut read, "future").await {
            Err(error) => error,
            Ok(_) => panic!("an unknown request must be answered with an error"),
        };
        assert!(error.contains("无法识别"), "{error}");

        // The connection keeps serving the requests it does understand.
        wire::write(&mut write, &Frame::Request { id: "known".into(), operation: Operation::GetSettings }).await.unwrap();
        assert!(response_for(&mut read, "known").await.is_ok());

        stop.cancel();
        server.await.unwrap().unwrap();
    }
}
