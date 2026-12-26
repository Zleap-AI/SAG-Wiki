//! Recurring writing jobs. The local service owns the clock and the run claim.
//! Only completed documents advance the per-task input snapshot.
use crate::{
    service::{EventSink, Service},
    store::{self, Store},
};
use anyhow::{ensure, Context, Result};
use chrono::{Datelike, Duration, Local, Months, NaiveDate, NaiveTime, Timelike};
use rusqlite::{params, OptionalExtension};
use sag_protocol::{
    scheduled::{Action, Frequency, Task},
    EventEnvelope, ServiceEvent,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::runtime::Handle;

pub(crate) mod agent;
mod writing;

pub(crate) struct Progress {
    started: std::time::Instant,
    model: String,
    stage: &'static str,
    read: usize,
    total: usize,
    batch: usize,
    batches: usize,
    characters: usize,
    calls: Vec<(usize, Option<usize>)>,
}

// Only counts and the model name are shared. Never store draft text or reasoning.
struct Tracker<'a> {
    service: &'a Service,
    id: String,
    preview: Option<&'a EventSink>,
}

impl<'a> Tracker<'a> {
    fn start(service: &'a Service, id: String, preview: Option<&'a EventSink>) -> Result<Self> {
        use std::collections::hash_map::Entry;
        let mut active = service.writing_progress.lock().unwrap();
        let Entry::Vacant(slot) = active.entry(id.clone()) else {
            anyhow::bail!("任务正在运行");
        };
        slot.insert(Progress {
            started: std::time::Instant::now(),
            model: String::new(),
            stage: "scanning",
            read: 0,
            total: 0,
            batch: 0,
            batches: 0,
            characters: 0,
            calls: Vec::new(),
        });
        Ok(Self {
            service,
            id,
            preview,
        })
    }

    fn send_text(&self, text: &str) {
        let Some(app) = self.preview else { return };
        let _ = app.bus.send((
            Some(app.owner.clone()),
            EventEnvelope {
                request_id: app.request_id.clone(),
                event: ServiceEvent::TaskPreviewDelta {
                    id: self.id.clone(),
                    text: text.to_owned(),
                },
            },
        ));
    }

    fn update<T>(&self, apply: impl FnOnce(&mut Progress) -> T) -> T {
        apply(
            self.service
                .writing_progress
                .lock()
                .unwrap()
                .get_mut(&self.id)
                .unwrap(),
        )
    }
}

impl Drop for Tracker<'_> {
    fn drop(&mut self) {
        self.service
            .writing_progress
            .lock()
            .unwrap()
            .remove(&self.id);
    }
}

pub(crate) const SCHEMA: &str = "
 CREATE TABLE IF NOT EXISTS scheduled_templates(
 id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, prompt TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS scheduled_tasks(
 id TEXT PRIMARY KEY, config TEXT NOT NULL, due INTEGER, status TEXT NOT NULL DEFAULT 'ready', error TEXT);
 CREATE TABLE IF NOT EXISTS scheduled_inputs(
 task TEXT NOT NULL REFERENCES scheduled_tasks(id) ON DELETE CASCADE,
 path TEXT NOT NULL, fingerprint TEXT NOT NULL, PRIMARY KEY(task,path));
 CREATE TABLE IF NOT EXISTS scheduled_summaries(
 task TEXT NOT NULL REFERENCES scheduled_tasks(id) ON DELETE CASCADE,
 digest TEXT NOT NULL, summary TEXT NOT NULL, last_used INTEGER NOT NULL, PRIMARY KEY(task,digest));
 CREATE INDEX IF NOT EXISTS scheduled_summary_age ON scheduled_summaries(last_used);
 CREATE TABLE IF NOT EXISTS scheduled_runs(
 task TEXT NOT NULL REFERENCES scheduled_tasks(id) ON DELETE CASCADE,
 started INTEGER NOT NULL, elapsed_ms INTEGER NOT NULL, status TEXT NOT NULL,
 error TEXT, report_created INTEGER, usage TEXT);
 CREATE INDEX IF NOT EXISTS scheduled_run_time ON scheduled_runs(task, started DESC);
 CREATE TABLE IF NOT EXISTS scheduled_results(
 path TEXT PRIMARY KEY, task TEXT NOT NULL, title TEXT NOT NULL, created INTEGER NOT NULL, excerpt TEXT NOT NULL, dismissed INTEGER NOT NULL DEFAULT 0);
 CREATE INDEX IF NOT EXISTS scheduled_by_time ON scheduled_results(created DESC);";

const SUMMARY_TTL_MS: i64 = 30 * 24 * 60 * 60 * 1000;

fn prune_summaries(store: &Store) -> Result<()> {
    let db = store.connection();
    let cutoff = store::now() - SUMMARY_TTL_MS;
    // Avoid a write transaction on idle scheduler ticks.
    if db.query_row(
        "SELECT EXISTS(SELECT 1 FROM scheduled_summaries WHERE last_used<=?)",
        [cutoff],
        |row| row.get::<_, bool>(0),
    )? {
        db.execute(
            "DELETE FROM scheduled_summaries WHERE last_used<=?",
            [cutoff],
        )?;
    }
    Ok(())
}

pub fn initialize(store: &Store) -> Result<()> {
    store.connection().execute("UPDATE scheduled_tasks SET status='ready',due=CASE WHEN due IS NOT NULL THEN 0 END WHERE status='running'",[])?;
    prune_summaries(store)
}

fn next_run(t: &Task, now: chrono::DateTime<Local>) -> Result<Option<i64>> {
    use Frequency::*;
    let frequency = t
        .frequency
        .unwrap_or(if t.day == 0 { Daily } else { Weekly });
    let day = u32::from(t.day);
    let month = u32::from(t.month.unwrap_or(0));
    let valid = match frequency {
        Hourly | Daily => day == 0,
        Weekly => (1..=7).contains(&day),
        Monthly => (1..=31).contains(&day),
        Yearly => NaiveDate::from_ymd_opt(2000, month, day).is_some(),
    };
    ensure!(valid, "无效的执行日期");
    let time = NaiveTime::parse_from_str(&t.time, "%H:%M").context("无效的执行时间")?;
    if !t.enabled {
        return Ok(None);
    }
    let today = now.date_naive();
    // Check the current period and the next two in case a local time is skipped.
    for offset in 0..=2 {
        let candidate = match frequency {
            Hourly => {
                today.and_hms_opt(now.hour(), time.minute(), 0).unwrap() + Duration::hours(offset)
            }
            Daily => (today + Duration::days(offset)).and_time(time),
            Weekly => {
                let ahead = (day + 7 - today.weekday().number_from_monday()) % 7;
                (today + Duration::days(i64::from(ahead) + 7 * offset)).and_time(time)
            }
            Monthly | Yearly => {
                let first = match frequency {
                    Monthly => today.with_day(1).unwrap() + Months::new(offset as u32),
                    _ => NaiveDate::from_ymd_opt(today.year() + offset as i32, month, 1).unwrap(),
                };
                // Clamp only this occurrence, preserving the requested day for later months.
                first
                    .with_day(day)
                    .unwrap_or_else(|| first + Months::new(1) - Duration::days(1))
                    .and_time(time)
            }
        };
        if let Some(at) = candidate.and_local_timezone(Local).earliest() {
            if at > now {
                return Ok(Some(at.timestamp_millis()));
            }
        }
    }
    anyhow::bail!("无法确定下次执行时间")
}

fn directory(store: &Store, path: &str) -> Result<PathBuf> {
    let dir = store.authorize(Path::new(path))?;
    ensure!(
        dir.is_dir() && !crate::docling::in_output(&dir),
        "请选择知识库内的文件夹"
    );
    Ok(dir)
}

pub(crate) fn folder_name(name: &str) -> Result<&str> {
    let name = name.trim();
    ensure!(
        !name.is_empty()
            && !name.starts_with('.')
            && !name.ends_with('.')
            && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
            && !name.chars().any(char::is_control),
        "文件夹名称无效"
    );
    Ok(name)
}

fn create_folder(store: &Store, parent: &str, name: &str) -> Result<String> {
    let name = folder_name(name)?;
    let target = directory(store, parent)?.join(name);
    ensure!(
        !store.is_excluded(&target)?,
        "此路径已从知识库移除，请先重新添加"
    );
    fs::create_dir(&target)
        .with_context(|| format!("无法新建文件夹「{name}」，请检查名称和写入权限"))?;
    store::path_text(&target)
}

const OUTPUT_LIMIT: &str = "模型输出达到上限，未保存报告。请缩短目标篇幅或减少资料后重试。";

const MODEL_TIMEOUT: &str = "模型响应超时，未保存报告。请稍后重试。";

// Translate legacy model errors without rewriting stored run history.
fn task_error(error: Option<String>) -> Option<String> {
    error.map(|message| match message.as_str() {
        crate::models::CHAT_LENGTH_ERROR | crate::models::RESPONSES_LENGTH_ERROR => OUTPUT_LIMIT.into(),
        "error decoding response body: request or response body error: operation timed out" => MODEL_TIMEOUT.into(),
        _ => message,
    })
}

fn task_rows(db: &rusqlite::Connection) -> Result<Vec<Value>> {
    let mut q = db.prepare(
        "SELECT config,due,status,error,
         (SELECT rowid FROM scheduled_runs WHERE task=t.id ORDER BY started DESC,rowid DESC LIMIT 1)
         FROM scheduled_tasks t ORDER BY t.rowid DESC",
    )?;
    let mut rows = q.query([])?;
    let mut tasks = Vec::new();
    while let Some(r) = rows.next()? {
        let config: Task = serde_json::from_str(&r.get::<_, String>(0)?)?;
        tasks.push(json!({
            "task":config, "due":r.get::<_,Option<i64>>(1)?, "status":r.get::<_,String>(2)?,
            "error":task_error(r.get::<_,Option<String>>(3)?), "last_run":r.get::<_,Option<i64>>(4)?
        }));
    }
    Ok(tasks)
}

fn list(store: &Store) -> Result<Value> {
    let excluded = store.excluded_directories()?;
    let db = store.connection();
    let roots = db
        .prepare("SELECT path FROM roots")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let tasks = task_rows(&db)?;
    let mut q = db.prepare(
        "SELECT path,task,title,created,excerpt FROM scheduled_results WHERE dismissed=0 ORDER BY created DESC",
    )?;
    let mut results = Vec::new();
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        let path: String = r.get(0)?;
        let file = Path::new(&path);
        if roots.iter().any(|root| file.starts_with(root))
            && !excluded.iter().any(|dir| file.starts_with(dir))
        {
            results.push(json!({"path":path,"task":r.get::<_,String>(1)?,"title":r.get::<_,String>(2)?,"created":r.get::<_,i64>(3)?,"excerpt":r.get::<_,String>(4)?}));
        }
    }
    let templates = db.prepare("SELECT id,name,prompt FROM scheduled_templates ORDER BY rowid DESC")?
        .query_map([], |r| Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"prompt":r.get::<_,String>(2)?})))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"tasks":tasks,"results":results,"templates":templates}))
}
fn get(db: &rusqlite::Connection, id: &str) -> Result<Task> {
    let raw: String = db
        .query_row(
            "SELECT config FROM scheduled_tasks WHERE id=? AND status!='running'",
            [id],
            |r| r.get(0),
        )
        .optional()?
        .context("任务正在运行或已被删除")?;
    Ok(serde_json::from_str(&raw)?)
}
fn validate_sources(store: &Store, task: &mut Task) -> Result<()> {
    task.name = task.name.trim().to_owned();
    ensure!(
        !task.name.is_empty() && task.name.chars().count() <= 60 && !task.prompt.trim().is_empty(),
        "请填写任务名称和写作要求"
    );
    ensure!(!task.sources.is_empty() || !task.tools.is_empty(), "请选择资料文件夹或工具");
    for source in &mut task.sources {
        *source = store::path_text(&directory(store, source)?)?;
    }
    Ok(())
}

fn validate_task(store: &Store, task: &mut Task) -> Result<Option<i64>> {
    validate_sources(store, task)?;
    writing::task_settings(store, task)?;
    task.output = store::path_text(&directory(store, &task.output)?)?;
    next_run(task, Local::now())
}

// An Agent confirmation applies only to the version shown to the user.
fn checked_task(db: &rusqlite::Connection, id: &str, expected: Option<&Task>) -> Result<Task> {
    let task = get(db, id)?;
    ensure!(expected.is_none_or(|before| before == &task), "任务已更改，请重新确认");
    Ok(task)
}

fn save(store: &Store, mut task: Task, expected: Option<&Task>) -> Result<String> {
    let due = validate_task(store, &mut task)?;
    let mut db = store.connection();
    let tx = db.transaction()?;
    if task.id.is_empty() {
        task.id = uuid::Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO scheduled_tasks(id,config,due) VALUES(?,?,?)",
            params![task.id, serde_json::to_string(&task)?, due],
        )?;
    } else {
        let old = checked_task(&tx, &task.id, expected)?;
        let scope_changed = old.sources != task.sources || old.range != task.range;
        if scope_changed {
            tx.execute("DELETE FROM scheduled_inputs WHERE task=?", [&task.id])?;
        }
        if scope_changed
            || old.model != task.model
            || old.name != task.name
            || old.template != task.template
            || old.prompt != task.prompt
        {
            tx.execute("DELETE FROM scheduled_summaries WHERE task=?", [&task.id])?;
        }
        tx.execute(
            "UPDATE scheduled_tasks SET config=?,due=?,status='ready',error=NULL WHERE id=?",
            params![serde_json::to_string(&task)?, due, task.id],
        )?;
    }
    tx.commit()?;
    Ok(task.id)
}

fn remove(store: &Store, id: &str, expected: Option<&Task>) -> Result<()> {
    let db = store.connection();
    checked_task(&db, id, expected)?;
    db.execute("DELETE FROM scheduled_tasks WHERE id=?", [id])?;
    Ok(())
}

fn enable(store: &Store, id: &str, enabled: bool, expected: Option<&Task>) -> Result<()> {
    let db = store.connection();
    let mut task = checked_task(&db, id, expected)?;
    task.enabled = enabled;
    db.execute(
        "UPDATE scheduled_tasks SET config=?,due=? WHERE id=?",
        params![
            serde_json::to_string(&task)?,
            next_run(&task, Local::now())?,
            id
        ],
    )?;
    Ok(())
}

fn progress(service: &Service, id: &str) -> Value {
    let active = service.writing_progress.lock().unwrap();
    match active.get(id) {
        Some(p) => json!({
            "stage":p.stage, "model":p.model, "elapsed":p.started.elapsed().as_secs(),
            "read":p.read, "total":p.total, "batch":p.batch, "batches":p.batches, "characters":p.characters
        }),
        None => Value::Null,
    }
}

fn history(store: &Store, id: &str, limit: i64) -> Result<Vec<Value>> {
    let db = store.connection();
    let mut query = db.prepare(
        "SELECT started,elapsed_ms,status,error,report_created,usage FROM scheduled_runs
         WHERE task=? ORDER BY started DESC,rowid DESC LIMIT ?",
    )?;
    let mut rows = query.query(params![id, limit])?;
    let mut runs = Vec::new();
    while let Some(row) = rows.next()? {
        let usage = row.get::<_, Option<String>>(5)?
            .map(|text| serde_json::from_str::<Value>(&text)).transpose()?;
        runs.push(json!({
            "started":row.get::<_,i64>(0)?, "elapsed_ms":row.get::<_,i64>(1)?,
            "status":row.get::<_,String>(2)?, "error":task_error(row.get::<_,Option<String>>(3)?),
            "report_created":row.get::<_,Option<i64>>(4)?, "usage":usage
        }));
    }
    Ok(runs)
}

pub fn handle(
    service: &Arc<Service>,
    action: Action,
    runtime: &Handle,
    app: &EventSink,
) -> Result<Value> {
    let store = &service.store;
    if app.owner.starts_with("web:") {
        match &action {
            Action::ConfirmDraft { .. } | Action::ReviseDraft { .. } => anyhow::bail!("请在桌面端管理工具任务"),
            Action::Run { id } | Action::Enable { id, .. } | Action::Remove { id } =>
                ensure!(get(&store.connection(), id)?.tools.is_empty(), "请在桌面端管理工具任务"),
            Action::Save { task } if !task.id.is_empty() =>
                ensure!(task.tools.is_empty() && get(&store.connection(), &task.id)?.tools.is_empty(), "请在桌面端管理工具任务"),
            Action::Save { task } | Action::Preview { task, .. } | Action::Estimate { task } =>
                ensure!(task.tools.is_empty(), "请在桌面端管理工具任务"),
            _ => {}
        }
    }
    match action {
        Action::List => return list(store),
        Action::ReviseDraft { id, draft, instruction } => {
            ensure!(!instruction.trim().is_empty(), "追加指令不能为空");
            crate::service::respond_task(service, app, id, crate::service::Approval::ReviseDraft(Box::new(draft), instruction))?;
            return Ok(Value::Null);
        }
        Action::ConfirmDraft { id, task } => {
            crate::service::respond_task(service, app, id, crate::service::Approval::ConfirmDraft(Box::new(task)))?;
            return Ok(Value::Null);
        }
        Action::History { id } => return Ok(Value::Array(history(store, &id, -1)?)),
        Action::Estimate { mut task } => {
            validate_sources(store, &mut task)?;
            return runtime.block_on(writing::estimate(service, &task));
        }
        Action::Preview {
            mut task,
            preview_id,
        } => {
            validate_sources(store, &mut task)?;
            let id = preview_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            let tracker = Tracker::start(service, format!("preview:{id}"), Some(app))?;
            return runtime.block_on(writing::preview(service, &task, &tracker));
        }
        Action::Progress { id } => return Ok(progress(service, &id)),
        Action::SaveTemplate { id, name, prompt } => {
            let name = name.trim();
            ensure!(
                !name.is_empty() && name.chars().count() <= 60 && !prompt.trim().is_empty(),
                "请填写模板名称和写作要求"
            );
            let db = store.connection();
            let changed = if id.is_empty() {
                db.execute("INSERT INTO scheduled_templates(id,name,prompt) VALUES(?,?,?) ON CONFLICT(name) DO NOTHING",
                    params![uuid::Uuid::new_v4().to_string(), name, prompt])?
            } else {
                db.execute(
                    "UPDATE OR IGNORE scheduled_templates SET name=?,prompt=? WHERE id=?",
                    params![name, prompt, id],
                )?
            };
            ensure!(changed == 1, "模板名称已存在或模板已被删除");
        }
        Action::RemoveTemplate { id } => {
            store
                .connection()
                .execute("DELETE FROM scheduled_templates WHERE id=?", [id])?;
        }
        Action::Save { task } => { save(store, task, None)?; }
        Action::Enable { id, enabled } => enable(store, &id, enabled, None)?,
        Action::RemoveResult { path, task, created } => {
            // Keep the output path so future runs still exclude the report and its images.
            // A later report can reuse the same filename after the original is moved.
            store.connection().execute(
                "UPDATE scheduled_results SET dismissed=1,title='',excerpt=''
                 WHERE path=? AND task=? AND created=?",
                params![path, task, created],
            )?;
        }
        Action::Remove { id } => remove(store, &id, None)?,
        Action::Run { id } => start(service, runtime, &id, false, None)?,
        Action::CreateFolder { parent, name } => {
            let path = create_folder(store, &parent, &name)?;
            changed(service);
            return Ok(json!(path));
        }
    }
    list(store)
}

fn changed(service: &Service) {
    let _ = service.events.send((
        None,
        EventEnvelope {
            request_id: None,
            event: ServiceEvent::DataChanged,
        },
    ));
}

pub fn tick(service: &Arc<Service>, runtime: &Handle) -> Result<()> {
    // Start one due task at a time so waking a host cannot flood the model.
    let due:Option<String>=service.store.connection().query_row(
        "SELECT id FROM scheduled_tasks WHERE due<=? AND NOT EXISTS(SELECT 1 FROM scheduled_tasks WHERE status='running') ORDER BY due LIMIT 1",
        [store::now()],|r|r.get(0)).optional()?;
    if let Some(id) = due {
        start(service, runtime, &id, true, None)?
    }
    prune_summaries(&service.store)
}

fn claim(store: &Store, id: &str, automatic: bool, expected: Option<&Task>) -> Result<Option<Task>> {
    let db = store.connection();
    let t = checked_task(&db, id, expected)?;
    let now = Local::now();
    let updated=db.execute("UPDATE scheduled_tasks SET status='running',error=NULL,due=? WHERE id=? AND (?=0 OR due<=?)",params![next_run(&t,now)?,id,automatic,now.timestamp_millis()])?;
    Ok((updated == 1).then_some(t))
}

fn start(service: &Arc<Service>, runtime: &Handle, id: &str, automatic: bool, expected: Option<&Task>) -> Result<()> {
    let access = service
        .writing_access
        .clone()
        .try_read_owned()
        .context("正在清理数据或退出")?;
    ensure!(!service.stop.is_cancelled(), "已停止");
    let Some(task) = claim(&service.store, id, automatic, expected)? else {
        return Ok(());
    };
    let service = service.clone();
    runtime.spawn(async move {
        let _access = access;
        let started = store::now();
        let clock = std::time::Instant::now();
        let result = writing::run(&service, &task).await;
        // A shutdown can interrupt the model call. Keep the claim so startup
        // reschedules this run instead of skipping it until the next period.
        if result.is_err() && service.stop.is_cancelled() {
            return;
        }
        let (status, error, report) = match result {
            Ok(Some(report)) => ("complete", None, Some(report)),
            Ok(None) => ("unchanged", None, None),
            Err(e) => ("failed", Some(format!("{e:#}")), None),
        };
        let elapsed = clock.elapsed().as_millis() as i64;
        let db = service.store.connection();
        // The task must become runnable even if writing its history fails.
        if let Err(e) = db.execute(
            "INSERT INTO scheduled_runs(task,started,elapsed_ms,status,error,report_created,usage)
             VALUES(?,?,?,?,?,?,?)",
            params![task.id, started, elapsed, status, error, report.as_ref().map(|r| r.created),
                report.as_ref().map(|r| &r.usage)],
        ) {
            eprintln!("无法保存定时任务运行记录：{e}");
        }
        if let Err(e) = db.execute(
            "UPDATE scheduled_tasks SET status=?,error=? WHERE id=?",
            params![status, error, task.id],
        ) {
            eprintln!("无法保存定时任务状态：{e}");
        }
        drop(db);
        changed(&service);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use sag_protocol::scheduled::Range;

    fn task(root: &str) -> Task {
        Task {
            id: String::new(),
            name: "周报".into(),
            prompt: "写一份周报".into(),
            model: String::new(),
            tools: Default::default(),
            sources: vec![root.into()],
            output: root.into(),
            range: Range::Changes,
            frequency: None,
            month: None,
            day: 5,
            time: "18:00".into(),
            enabled: true,
            template: "weekly".into(),
        }
    }

    #[test]
    fn old_task_errors_do_not_promise_a_saved_partial_report() {
        for message in [crate::models::CHAT_LENGTH_ERROR, crate::models::RESPONSES_LENGTH_ERROR] {
            assert_eq!(task_error(Some(message.into())).as_deref(), Some(OUTPUT_LIMIT));
        }
        let timeout = "error decoding response body: request or response body error: operation timed out";
        assert_eq!(task_error(Some(timeout.into())).as_deref(), Some(MODEL_TIMEOUT));
        assert_eq!(task_error(Some("timeout".into())).as_deref(), Some("timeout"));
        assert_eq!(task_error(None), None);
    }

    #[tokio::test]
    async fn scheduled_stream_can_outlast_idle_timeout_but_stalls_never_publish() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::time::{sleep, Duration};

        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path().join("data")).unwrap();
        let store = &service.store;
        let root = dir.path().join("library");
        fs::create_dir(&root).unwrap();
        let path = store.add_root(&root).unwrap();
        let source = Path::new(&path).join("news.md");
        fs::write(&source, "新闻").unwrap();
        store.index_file(&path, &source, 1000).unwrap();
        let mut task = task(&path);
        task.id = save(store, task.clone(), None).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut settings = store.settings().unwrap();
        settings.answer.url = format!("http://{}", listener.local_addr().unwrap());
        settings.answer.model = "test".into();
        settings.model_proxy.mode = crate::types::ProxyMode::None;
        settings.runtime.retry_total_secs = 5;
        settings.runtime.retry_count = 0;
        store.save_settings(&settings).unwrap();
        crate::models::save_secret(&service.data_dir, "answer", "test").unwrap();
        // Scale down the UI's minimum timeout only in this temporary library.
        store.connection().execute(
            "UPDATE preferences SET value=json_set(value, '$.timeout_secs', 1)", [],
        ).unwrap();

        let model = async {
            for stalled in [true, false] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = [0; 8192];
                assert!(socket.read(&mut buf).await.unwrap() > 0);
                socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").await.unwrap();
                let chunk = b"data: {\"choices\":[{\"delta\":{\"content\":\"news\"}}]}\n\n";
                socket.write_all(chunk).await.unwrap();
                if stalled {
                    // Wait for the client to abandon the unfinished stream.
                    while socket.read(&mut buf).await.unwrap() != 0 {}
                    continue;
                }
                for _ in 0..5 {
                    sleep(Duration::from_millis(250)).await;
                    socket.write_all(chunk).await.unwrap();
                }
                socket.write_all(b"data: [DONE]\n\n").await.unwrap();
            }
        };
        let runs = async {
            let error = tokio::time::timeout(Duration::from_secs(3), writing::run(&service, &task))
                .await.expect("idle timeout must fire before the five-second total limit")
                .err().unwrap();
            assert_eq!(error.to_string(), MODEL_TIMEOUT);
            assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
            assert!(writing::run(&service, &task).await.unwrap().is_some());
            let result = list(store).unwrap();
            assert!(result["results"][0]["excerpt"].as_str().unwrap().contains("newsnewsnewsnewsnewsnews"));
        };
        tokio::time::timeout(Duration::from_secs(12), async { tokio::join!(model, runs) }).await.unwrap();
    }

    #[test]
    fn scheduled_local_clock_and_disabled_tasks() {
        let now = Local.with_ymd_and_hms(2026, 12, 18, 18, 0, 0).unwrap();
        let mut t = task("");
        assert_eq!(
            next_run(&t, now).unwrap(),
            Some(
                Local
                    .with_ymd_and_hms(2026, 12, 25, 18, 0, 0)
                    .unwrap()
                    .timestamp_millis()
            )
        );
        t.day = 0;
        t.time = "18:01".into();
        assert_eq!(
            next_run(&t, now).unwrap(),
            Some(now.timestamp_millis() + 60000)
        );
        t.enabled = false;
        assert_eq!(next_run(&t, now).unwrap(), None);
        t.time = "28:00".into();
        assert!(next_run(&t, now).is_err());
    }

    #[tokio::test]
    async fn scheduled_parallel_batches_preserve_order_and_original_citations() {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        use tokio::net::{TcpListener, TcpStream};
        use tokio::time::{timeout, Duration};

        async fn request(listener: &TcpListener) -> (TcpStream, String) {
            let mut socket = BufReader::new(listener.accept().await.unwrap().0);
            let mut length = 0;
            loop {
                let mut line = String::new();
                socket.read_line(&mut line).await.unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut bytes = vec![0; length];
            socket.read_exact(&mut bytes).await.unwrap();
            let request: Value = serde_json::from_slice(&bytes).unwrap();
            let content = request["messages"][1]["content"].as_str().unwrap();
            (
                socket.into_inner(),
                content
                    .split_once("--- SOURCES ---\n")
                    .unwrap()
                    .1
                    .to_string(),
            )
        }

        async fn reply(mut socket: TcpStream, text: &str) {
            let data = json!({"choices":[{"delta":{"content":text}}]});
            let body = format!("data: {data}\n\ndata: [DONE]\n\n");
            let response = crate::models::transport_tests::http("text/event-stream", &body);
            socket.write_all(response.as_bytes()).await.unwrap();
        }

        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path().join("data")).unwrap();
        let store = &service.store;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut settings = store.settings().unwrap();
        settings.answer.url = format!("http://{}", listener.local_addr().unwrap());
        settings.answer.model = "test".into();
        settings.model_proxy.mode = crate::types::ProxyMode::None;
        settings.answer_context_tokens = 4096;
        settings.answer_output_tokens = 1024;
        store.save_settings(&settings).unwrap();
        crate::models::save_secret(&service.data_dir, "answer", "test").unwrap();

        let root = dir.path().join("library");
        fs::create_dir(&root).unwrap();
        let path = store.add_root(&root).unwrap();
        let source = Path::new(&path).join("news.md");
        let image = source.with_extension("png");
        image::RgbImage::new(30, 20).save(&image).unwrap();
        let png = fs::read(&image).unwrap();
        let original = format!(
            "原始新闻\n\n![照片](news.png)\n\n{}",
            format!("{}\n\n", "项目资料".repeat(50)).repeat(90)
        );
        fs::write(&source, &original).unwrap();
        store.index_file(&path, &source, 1000).unwrap();
        let mut t = task(&path);
        t.id = save(store, t.clone(), None).unwrap();
        let estimate = writing::estimate(&service, &t).await.unwrap();
        let batches = estimate["batches"].as_u64().unwrap() as usize;
        assert!(batches > 4);

        let model = async {
            let mut held = Vec::new();
            for _ in 0..4 {
                held.push(request(&listener).await);
            }
            assert!(timeout(Duration::from_millis(80), listener.accept())
                .await
                .is_err());
            fs::write(&source, "下一次更新").unwrap();
            store.index_file(&path, &source, 1000).unwrap();
            image::RgbImage::new(40, 40).save(&image).unwrap();
            let first = held
                .iter()
                .position(|(_, s)| s.contains("原始新闻"))
                .unwrap();
            let (slow, _) = held.remove(first);
            for (socket, _) in held {
                reply(socket, "后续摘要").await;
            }
            for _ in 4..batches {
                let (socket, text) = request(&listener).await;
                assert!(!text.contains("下一次更新"));
                reply(socket, "后续摘要").await;
            }
            {
                let active = service.writing_progress.lock().unwrap();
                let progress = &active[&t.id];
                assert_eq!(progress.batches, batches);
                assert!(progress.batch > 0 && progress.batch < batches);
            }
            reply(slow, "首批摘要[S1] [[F1]]").await;
            let (socket, text) = request(&listener).await;
            assert!(text.starts_with("首批摘要"));
            assert_eq!(text.matches("后续摘要").count(), batches - 1);
            reply(socket, "新闻[S1] [[F1]]").await;
        };
        let (result, ()) = timeout(Duration::from_secs(15), async {
            tokio::join!(writing::run(&service, &t), model)
        })
        .await
        .unwrap();
        result.unwrap().unwrap();
        let results = list(store).unwrap();
        let report = Path::new(results["results"][0]["path"].as_str().unwrap());
        let header = crate::notes::parse(
            &fs::read_to_string(report).unwrap(),
            report.parent().unwrap(),
        )
        .unwrap();
        assert_eq!(header.sources[0].text, "原始新闻");
        assert_eq!(header.sources[0].hash, store::hash(original.as_bytes()));
        let photo = fs::read_dir(report.with_extension("assets"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(photo.path()).unwrap(), png);
        assert_eq!(writing::estimate(&service, &t).await.unwrap()["count"], 1);

        // Change only the first batch. The other summaries must be reused, but
        // the final report must still be drafted and billed on each run.
        fs::write(&source, original.replace("原始新闻", "更新新闻")).unwrap();
        store.index_file(&path, &source, 1000).unwrap();
        let yesterday = store::now() - 86_400_000;
        assert_eq!(
            store
                .connection()
                .execute("UPDATE scheduled_summaries SET last_used=?", [yesterday],)
                .unwrap(),
            batches
        );
        let model = async {
            let (socket, text) = request(&listener).await;
            assert!(text.contains("更新新闻"));
            reply(socket, "更新摘要[S1]").await;
            let (socket, text) = request(&listener).await;
            assert!(text.starts_with("更新摘要"));
            assert_eq!(text.matches("后续摘要").count(), batches - 1);
            reply(socket, "更新新闻[S1]").await;
        };
        let (result, ()) = timeout(Duration::from_secs(10), async {
            tokio::join!(writing::run(&service, &t), model)
        })
        .await
        .unwrap();
        let usage: Value = serde_json::from_str(&result.unwrap().unwrap().usage).unwrap();
        assert_eq!(usage["calls"].as_array().unwrap().len(), 2);
        assert_eq!(
            store
                .connection()
                .query_row(
                    "SELECT count(*) FROM scheduled_summaries WHERE last_used=?",
                    [yesterday],
                    |row| row.get::<_, usize>(0),
                )
                .unwrap(),
            1
        );
    }

    #[test]
    fn scheduled_summaries_expire_and_follow_task_lifetime() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let service = Service::open(dir.path().join("data"))?;
        let store = &service.store;
        let root = dir.path().join("library");
        fs::create_dir(&root)?;
        let mut t = task(&store.add_root(&root)?);
        t.id = save(store, t.clone(), None)?;
        let other = save(store, task(&t.output), None)?;
        let count = || {
            store
                .connection()
                .query_row("SELECT count(*) FROM scheduled_summaries", [], |row| {
                    row.get::<_, usize>(0)
                })
                .unwrap()
        };
        let cutoff = store::now() - SUMMARY_TTL_MS;
        store.connection().execute(
            "INSERT INTO scheduled_summaries VALUES (?1,'expired','old',?3),
              (?1,'current','recent',?4), (?2,'current','recent',?4)",
            params![t.id, other, cutoff, cutoff + 86_400_000],
        )?;
        initialize(store)?;
        assert_eq!(count(), 2);
        t.time = "13:00".into();
        save(store, t.clone(), None)?;
        assert_eq!(count(), 2);
        t.prompt = "只写本周进展".into();
        save(store, t, None)?;
        assert_eq!(count(), 1);
        remove(store, &other, None)?;
        assert_eq!(count(), 0);
        Ok(())
    }

    #[tokio::test]
    async fn scheduled_selected_tools_run_with_or_without_local_material() -> Result<()> {
        use crate::models::transport_tests::{http, servers};
        let dir = tempfile::tempdir()?;
        let service = Service::open(dir.path().join("data"))?;
        let store = &service.store;
        let root = dir.path().join("library");
        fs::create_dir(&root)?;
        let path = store.add_root(&root)?;
        let source = Path::new(&path).join("notes.md");
        fs::write(&source, "周报资料")?;
        store.index_file(&path, &source, 1000)?;
        let mut settings = store.settings()?;
        settings.answer.model = "test".into();
        settings.model_proxy.mode = crate::types::ProxyMode::None;
        settings.mcp_servers = vec![crate::mcp::tests::local_server()];
        settings.model_profiles.entry("test".into()).or_default().mcp_servers = vec!["test".into()];
        let mut t = task(&path);
        t.sources.clear();
        assert!(validate_task(store, &mut t).is_err());
        t.tools.insert(crate::local_tools::ID.into(), vec!["bash".into()]);
        assert!(validate_task(store, &mut t).is_err());
        t.tools.clear();
        t.tools.insert("test".into(), vec!["echo".into()]);
        settings.mcp_servers[0].require_confirmation = true;
        store.save_settings(&settings)?;
        assert!(validate_task(store, &mut t).is_err());
        settings.mcp_servers[0].require_confirmation = false;
        let reply = |delta: Value| {
            let data = json!({"choices":[{"delta":delta}]});
            http("text/event-stream", &format!("data: {data}\n\ndata: [DONE]\n\n"))
        };
        crate::models::save_secret(&service.data_dir, "answer", "test")?;
        settings.answer.url = servers(vec![reply(json!({"content":"未经工具验证的回答"}))]);
        store.save_settings(&settings)?;
        t.id = save(store, t.clone(), None)?;
        let failure = writing::run(&service, &t).await.err().unwrap();
        assert!(failure.to_string().contains("模型未调用所选工具"));
        assert!(list(store)?["results"].as_array().unwrap().is_empty());
        for mixed in [false, true] {
            let mut responses = vec![];
            if mixed {
                t.sources = vec![path.clone()];
                responses.push(reply(json!({"content":"资料摘要 [S1]"})));
            }
            responses.push(reply(json!({"tool_calls":[{"index":0,"id":"lookup","type":"function","function":{"name":"mcp_0_0","arguments":"{\"text\":\"新闻\"}"}}]})));
            responses.push(reply(json!({"content":"本期内容 [链接](https://example.org)"})));
            settings.answer.url = servers(responses);
            store.save_settings(&settings)?;
            t.id = save(store, t.clone(), None)?;
            assert_eq!(writing::estimate(&service, &t).await?["count"], usize::from(mixed));
            let report = writing::run(&service, &t).await?.unwrap();
            let usage: Value = serde_json::from_str(&report.usage)?;
            assert_eq!(usage["calls"].as_array().unwrap().len(), if mixed {3} else {2});
            let rows = list(store)?;
            assert_eq!(rows["results"].as_array().unwrap().len(), if mixed {2} else {1});
            assert!(rows["results"][0]["excerpt"].as_str().unwrap().contains("本期内容"));
        }
        Ok(())
    }

    #[test]
    fn scheduled_calendar_boundaries() {
        let at = |year, month, day, hour| {
            Local
                .with_ymd_and_hms(year, month, day, hour, 15, 0)
                .unwrap()
        };
        let mut t = task("");
        t.time = "09:15".into();
        t.frequency = Some(Frequency::Hourly);
        t.day = 0;
        let midnight = at(2027, 1, 1, 0);
        assert_eq!(
            next_run(&t, midnight - Duration::minutes(1)).unwrap(),
            Some(midnight.timestamp_millis())
        );
        assert_eq!(
            next_run(&t, midnight).unwrap(),
            Some(at(2027, 1, 1, 1).timestamp_millis())
        );
        t.frequency = Some(Frequency::Monthly);
        t.day = 31;
        let feb = at(2028, 2, 29, 9);
        assert_eq!(
            next_run(&t, at(2028, 1, 31, 9)).unwrap(),
            Some(feb.timestamp_millis())
        );
        assert_eq!(
            next_run(&t, feb).unwrap(),
            Some(at(2028, 3, 31, 9).timestamp_millis())
        );
        t.frequency = Some(Frequency::Yearly);
        t.month = Some(2);
        assert!(next_run(&t, feb).is_err());
        t.day = 29;
        assert_eq!(
            next_run(&t, feb).unwrap(),
            Some(at(2029, 2, 28, 9).timestamp_millis())
        );
        assert_eq!(
            next_run(&t, at(2027, 2, 28, 9)).unwrap(),
            Some(feb.timestamp_millis())
        );
        t.month = Some(13);
        assert!(next_run(&t, feb).is_err());
    }

    #[test]
    fn scheduled_results_from_an_existing_library_stay_visible_even_if_the_file_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sag.sqlite");
        let root = dir.path().join("library");
        fs::create_dir(&root).unwrap();
        {
            let db = rusqlite::Connection::open(&file).unwrap();
            db.execute_batch(
                "CREATE TABLE scheduled_results(path TEXT PRIMARY KEY, task TEXT NOT NULL,
                 title TEXT NOT NULL, created INTEGER NOT NULL, excerpt TEXT NOT NULL);",
            ).unwrap();
            db.execute(
                "INSERT INTO scheduled_results VALUES(?,'job','Report',42,'Summary')",
                [store::path_text(&root.canonicalize().unwrap().join("missing.md")).unwrap()],
            ).unwrap();
        }
        let db = Store::open(&file).unwrap();
        db.add_root(&root).unwrap();
        let snapshot = list(&db).unwrap();
        assert_eq!(snapshot["results"][0]["excerpt"], "Summary");
    }

    #[test]
    fn scheduled_agent_rejects_confirmation_after_task_changed() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("db/sag.sqlite")).unwrap();
        let root = dir.path().join("library");
        fs::create_dir(&root).unwrap();
        let mut old = task(&store.add_root(&root).unwrap());
        old.id = save(&store, old.clone(), None).unwrap();
        enable(&store, &old.id, false, None).unwrap();
        assert!(save(&store, old.clone(), Some(&old)).is_err());
        assert!(claim(&store, &old.id, false, Some(&old)).is_err());
        assert!(enable(&store, &old.id, true, Some(&old)).is_err());
        assert!(remove(&store, &old.id, Some(&old)).is_err());
        assert!(!get(&store.connection(), &old.id).unwrap().enabled);
    }

    #[test]
    fn scheduled_claim_once_and_create_only_inside_library() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(&dir.path().join("db/sag.sqlite")).unwrap();
        let root = dir.path().join("library");
        fs::create_dir(&root).unwrap();
        let path = db.add_root(&root).unwrap();
        for name in [".", "..", "/tmp", "../escape", r"a\b", ""] {
            assert!(create_folder(&db, &path, name).is_err());
        }
        assert!(create_folder(&db, dir.path().to_str().unwrap(), "outside").is_err());
        create_folder(&db, &path, "reports").unwrap();
        assert!(create_folder(&db, &path, "reports").is_err());
        save(&db, task(&path), None).unwrap();
        let rows = list(&db).unwrap();
        let id = rows["tasks"][0]["task"]["id"].as_str().unwrap();
        assert!(claim(&db, id, true, None).unwrap().is_none());
        db.connection()
            .execute("UPDATE scheduled_tasks SET due=0", [])
            .unwrap();
        assert!(claim(&db, id, true, None).unwrap().is_some());
        assert!(claim(&db, id, false, None).is_err());
        initialize(&db).unwrap();
        assert!(claim(&db, id, true, None).unwrap().is_some());
        assert!(list(&db).unwrap()["tasks"][0]["due"].as_i64().unwrap() > store::now());
    }
}
