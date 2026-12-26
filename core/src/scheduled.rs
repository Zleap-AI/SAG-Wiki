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

mod writing;

pub(crate) struct Progress {
    started: std::time::Instant,
    model: String,
    stage: &'static str,
    read: usize,
    total: usize,
    batch: usize,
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
 CREATE TABLE IF NOT EXISTS scheduled_runs(
 task TEXT NOT NULL REFERENCES scheduled_tasks(id) ON DELETE CASCADE,
 started INTEGER NOT NULL, elapsed_ms INTEGER NOT NULL, status TEXT NOT NULL,
 error TEXT, report_created INTEGER, usage TEXT);
 CREATE INDEX IF NOT EXISTS scheduled_run_time ON scheduled_runs(task, started DESC);
 CREATE TABLE IF NOT EXISTS scheduled_results(
 path TEXT PRIMARY KEY, task TEXT NOT NULL, title TEXT NOT NULL, created INTEGER NOT NULL, excerpt TEXT NOT NULL, dismissed INTEGER NOT NULL DEFAULT 0);
 CREATE INDEX IF NOT EXISTS scheduled_by_time ON scheduled_results(created DESC);";

pub fn initialize(store: &Store) -> Result<()> {
    store.connection().execute("UPDATE scheduled_tasks SET status='ready',due=CASE WHEN due IS NOT NULL THEN 0 END WHERE status='running'",[])?;
    Ok(())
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

// Older runs stored the chat prompt even though a failed task never published a report.
fn task_error(error: Option<String>) -> Option<String> {
    error.map(|message| match message.as_str() {
        crate::models::CHAT_LENGTH_ERROR | crate::models::RESPONSES_LENGTH_ERROR => OUTPUT_LIMIT.into(),
        _ => message,
    })
}

fn list(store: &Store) -> Result<Value> {
    let excluded = store.excluded_directories()?;
    let db = store.connection();
    let roots = db
        .prepare("SELECT path FROM roots")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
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
    ensure!(!task.sources.is_empty(), "请选择资料文件夹");
    for source in &mut task.sources {
        *source = store::path_text(&directory(store, source)?)?;
    }
    Ok(())
}

fn save(store: &Store, mut task: Task) -> Result<()> {
    validate_sources(store, &mut task)?;
    writing::task_settings(store, &task)?;
    task.output = store::path_text(&directory(store, &task.output)?)?;
    let due = next_run(&task, Local::now())?;
    let mut db = store.connection();
    let tx = db.transaction()?;
    if task.id.is_empty() {
        task.id = uuid::Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO scheduled_tasks(id,config,due) VALUES(?,?,?)",
            params![task.id, serde_json::to_string(&task)?, due],
        )?;
    } else {
        let old = get(&tx, &task.id)?;
        if old.sources != task.sources || old.range != task.range {
            tx.execute("DELETE FROM scheduled_inputs WHERE task=?", [&task.id])?;
        }
        tx.execute(
            "UPDATE scheduled_tasks SET config=?,due=?,status='ready',error=NULL WHERE id=?",
            params![serde_json::to_string(&task)?, due, task.id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub fn handle(
    service: &Arc<Service>,
    action: Action,
    runtime: &Handle,
    app: &EventSink,
) -> Result<Value> {
    let store = &service.store;
    match action {
        Action::List => return list(store),
        Action::History { id } => {
            let db = store.connection();
            let mut query = db.prepare(
                "SELECT started,elapsed_ms,status,error,report_created,usage FROM scheduled_runs
                 WHERE task=? ORDER BY started DESC,rowid DESC",
            )?;
            let mut rows = query.query([id])?;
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
            return Ok(Value::Array(runs));
        }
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
        Action::Progress { id } => {
            let active = service.writing_progress.lock().unwrap();
            return Ok(match active.get(&id) {
                Some(p) => json!({
                    "stage":p.stage, "model":p.model, "elapsed":p.started.elapsed().as_secs(),
                    "read":p.read, "total":p.total, "batch":p.batch, "characters":p.characters
                }),
                None => Value::Null,
            });
        }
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
        Action::Save { task } => save(store, task)?,
        Action::Enable { id, enabled } => {
            let db = store.connection();
            let mut task = get(&db, &id)?;
            task.enabled = enabled;
            db.execute(
                "UPDATE scheduled_tasks SET config=?,due=? WHERE id=?",
                params![
                    serde_json::to_string(&task)?,
                    next_run(&task, Local::now())?,
                    id
                ],
            )?;
        }
        Action::RemoveResult { path, task, created } => {
            // Keep the output path so future runs still exclude the report and its images.
            // A later report can reuse the same filename after the original is moved.
            store.connection().execute(
                "UPDATE scheduled_results SET dismissed=1,title='',excerpt=''
                 WHERE path=? AND task=? AND created=?",
                params![path, task, created],
            )?;
        }
        Action::Remove { id } => {
            ensure!(
                store.connection().execute(
                    "DELETE FROM scheduled_tasks WHERE id=? AND status!='running'",
                    [id]
                )? == 1,
                "任务正在运行或已被删除"
            );
        }
        Action::Run { id } => start(service, runtime, &id, false)?,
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
        start(service, runtime, &id, true)?
    }
    Ok(())
}

fn claim(store: &Store, id: &str, automatic: bool) -> Result<Option<Task>> {
    let db = store.connection();
    let t = get(&db, id)?;
    let now = Local::now();
    let updated=db.execute("UPDATE scheduled_tasks SET status='running',error=NULL,due=? WHERE id=? AND (?=0 OR due<=?)",params![next_run(&t,now)?,id,automatic,now.timestamp_millis()])?;
    Ok((updated == 1).then_some(t))
}

fn start(service: &Arc<Service>, runtime: &Handle, id: &str, automatic: bool) -> Result<()> {
    let access = service
        .writing_access
        .clone()
        .try_read_owned()
        .context("正在清理数据或退出")?;
    ensure!(!service.stop.is_cancelled(), "已停止");
    let Some(task) = claim(&service.store, id, automatic)? else {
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
        assert_eq!(task_error(Some("timeout".into())).as_deref(), Some("timeout"));
        assert_eq!(task_error(None), None);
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
        save(&db, task(&path)).unwrap();
        let rows = list(&db).unwrap();
        let id = rows["tasks"][0]["task"]["id"].as_str().unwrap();
        assert!(claim(&db, id, true).unwrap().is_none());
        db.connection()
            .execute("UPDATE scheduled_tasks SET due=0", [])
            .unwrap();
        assert!(claim(&db, id, true).unwrap().is_some());
        assert!(claim(&db, id, false).is_err());
        initialize(&db).unwrap();
        assert!(claim(&db, id, true).unwrap().is_some());
        assert!(list(&db).unwrap()["tasks"][0]["due"].as_i64().unwrap() > store::now());
    }
}
