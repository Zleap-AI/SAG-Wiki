//! Only desktop Q&A registers this tool. The scheduler owns all writes and execution.
use super::*;
use crate::mcp::ExternalTool;
use sag_protocol::scheduled::Range;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

pub(crate) struct Tasks {
    pub service: Arc<Service>,
    pub app: EventSink,
    pub query_id: String,
    pub scope: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    name: Option<String>,
    prompt: Option<String>,
    sources: Option<Vec<String>>,
    tools: Option<std::collections::BTreeMap<String, Vec<String>>>,
    output: Option<String>,
    model: Option<String>,
    frequency: Option<Frequency>,
    day: Option<u8>,
    month: Option<u8>,
    time: Option<String>,
    range: Option<Range>,
    enabled: Option<bool>,
}

fn draft(before: Option<&Task>, fields: Value) -> Result<Task> {
    let args: Options = serde_json::from_value(fields)?;
    let mut task = if let Some(task) = before {
        task.clone()
    } else {
        ensure!(args.frequency.is_some(), "请指定执行频率");
        Task {
            id: String::new(),
            name: String::new(),
            prompt: String::new(),
            sources: vec![],
            tools: Default::default(),
            output: String::new(),
            model: String::new(),
            frequency: None,
            day: 0,
            month: None,
            time: String::new(),
            range: Range::Changes,
            enabled: true,
            template: "custom".into(),
        }
    };
    if let Some(name) = args.name {
        task.name = name;
    }
    if let Some(prompt) = args.prompt {
        task.prompt = prompt;
    }
    if let Some(sources) = args.sources {
        task.sources = sources;
    }
    if let Some(tools) = args.tools {
        task.tools = tools;
    }
    if let Some(output) = args.output {
        task.output = output;
    }
    if let Some(model) = args.model {
        task.model = model;
    }
    if let Some(range) = args.range {
        task.range = range;
    }
    if let Some(enabled) = args.enabled {
        task.enabled = enabled;
    }
    if let Some(time) = args.time {
        task.time = time;
    }
    let old = task.frequency.unwrap_or(if task.day == 0 {
        Frequency::Daily
    } else {
        Frequency::Weekly
    });
    let frequency = args.frequency.unwrap_or(old);
    if frequency != old {
        task.day = 0;
        task.month = None;
    }
    task.frequency = Some(frequency);
    if let Some(day) = args.day {
        task.day = day;
    }
    if let Some(month) = args.month {
        task.month = Some(month);
    }
    ensure!(
        frequency == Frequency::Yearly || task.month.is_none(),
        "只有每年执行才需要月份"
    );
    ensure!(
        task.time.len() == 5 && task.time.as_bytes()[2] == b':',
        "请使用 HH:MM 格式填写执行时间"
    );
    Ok(task)
}

impl Tasks {
    fn path_in_scope(&self, path: &Path) -> bool {
        self.scope.is_empty() || self.scope.iter().any(|root| path.starts_with(root))
    }

    fn in_scope(&self, task: &Task) -> bool {
        task.sources
            .iter()
            .chain([&task.output])
            .all(|path| self.path_in_scope(Path::new(path)))
    }

    pub(crate) async fn call(
        &self,
        tool: &ExternalTool,
        mut args: Value,
        cancel: &CancellationToken,
    ) -> Result<Value> {
        let fields = args.as_object_mut().context("任务参数必须是对象")?;
        let action: String =
            serde_json::from_value(fields.remove("action").context("请指定任务操作")?)?;
        let store = &self.service.store;
        let id = fields
            .remove("id")
            .map(serde_json::from_value::<String>)
            .transpose()?;
        if matches!(action.as_str(), "list" | "create") {
            ensure!(id.is_none(), "此操作无需任务 ID");
        }
        if !matches!(action.as_str(), "create" | "update") {
            ensure!(fields.is_empty(), "请仅传入操作和任务 ID");
        }
        if action == "list" {
            let mut tasks = vec![];
            for mut row in task_rows(&store.connection())? {
                let task: Task = serde_json::from_value(row["task"].clone())?;
                if self.in_scope(&task) {
                    row["task"].as_object_mut().unwrap().remove("prompt");
                    row.as_object_mut().unwrap().remove("error");
                    if row["status"] == "running" {
                        row["progress"] = progress(&self.service, &task.id);
                    }
                    tasks.push(row);
                }
            }
            return Ok(json!({"tasks":tasks}));
        }
        let runtime = Handle::current();
        let before = if action == "create" {
            None
        } else {
            let id = id.context("请先查询任务 ID")?;
            if action == "history" {
                let raw: String = store.connection().query_row(
                    "SELECT config FROM scheduled_tasks WHERE id=?",
                    [&id],
                    |row| row.get(0),
                )?;
                let task = serde_json::from_str(&raw)?;
                ensure!(self.in_scope(&task), "任务超出本轮文件范围");
                let mut runs = history(store, &id, 20)?;
                for run in &mut runs {
                    // The output directory may have changed since this run.
                    let path: Option<String> = match run["report_created"].as_i64() {
                        Some(created) => store.connection().query_row(
                            "SELECT path FROM scheduled_results WHERE task=? AND created=? AND dismissed=0",
                            params![id, created], |row| row.get(0),
                        ).optional()?,
                        None => None,
                    };
                    run["report_path"] = json!(path.filter(|name| {
                        let file = Path::new(name);
                        self.path_in_scope(file)
                            && file.is_file()
                            && store.authorize(file).is_ok_and(|actual| actual == file)
                    }));
                }
                return Ok(json!({"runs":runs}));
            }
            let task = get(&store.connection(), &id)?;
            ensure!(self.in_scope(&task), "任务超出本轮文件范围");
            Some(task)
        };
        let toggle = action == "update" && fields.len() == 1 && fields.contains_key("enabled");
        let task = match action.as_str() {
            "update" if toggle => {
                let mut task = before.clone().unwrap();
                task.enabled = serde_json::from_value(args["enabled"].clone())?;
                task
            }
            "create" | "update" => {
                let mut task = draft(before.as_ref(), args)?;
                validate_task(store, &mut task)?;
                ensure!(self.in_scope(&task), "任务超出本轮文件范围");
                task
            }
            "run" | "delete" => before.clone().unwrap(),
            _ => anyhow::bail!("不支持此任务操作"),
        };
        let card = json!({"action":action,"task":task,"previous":before});
        use crate::service::Approval;
        let approval = crate::service::request_tool_approval(
            &self.service,
            &self.app,
            &self.query_id,
            tool.clone(),
            card,
            cancel,
        )
        .await?;
        let mut toggle = toggle;
        let task = match approval {
            Approval::Decision(true) => task,
            Approval::Decision(false) => return Ok(
                json!({"cancelled":true,"message":"用户未批准执行，未更改任务，不要重试。"}),
            ),
            Approval::ReviseDraft(draft, instruction) => {
                ensure!(matches!(action.as_str(), "create" | "update") && task.id == draft.id, "任务已更改，请重新确认");
                ensure!(self.in_scope(&draft), "任务超出本轮文件范围");
                return Ok(json!({"draft":draft,"revision":instruction,"message":"尚未保存。依据用户追加要求调整此草稿，再调用同一操作请求确认。"}));
            }
            Approval::ConfirmDraft(mut edited) => {
                ensure!(matches!(action.as_str(), "create" | "update") && task.id == edited.id, "任务已更改，请重新确认");
                validate_task(store, &mut edited)?;
                ensure!(self.in_scope(&edited), "任务超出本轮文件范围");
                toggle = false;
                *edited
            }
        };
        ensure!(!cancel.is_cancelled(), "已停止");
        let name = task.name.clone();
        let id = match action.as_str() {
            "update" if toggle => {
                enable(store, &task.id, task.enabled, before.as_ref())?;
                task.id
            }
            "create" | "update" => save(store, task, before.as_ref())?,
            "delete" => {
                remove(store, &task.id, before.as_ref())?;
                task.id
            }
            "run" => {
                start(&self.service, &runtime, &task.id, false, before.as_ref())?;
                task.id
            }
            _ => unreachable!(),
        };
        changed(&self.service);
        Ok(json!({"action":action,"id":id,"name":name,"status":if action=="run" {"started"} else {"success"}}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn agent_reports_live_progress_and_only_available_reports_in_scope() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let service = Service::open(dir.path().join("data"))?;
        let store = &service.store;
        let root = dir.path().join("library");
        fs::create_dir_all(root.join("reports"))?;
        let library = store.add_root(&root)?;
        let output = Path::new(&library).join("reports");
        let folder = store::path_text(&output)?;
        let task: Task = serde_json::from_value(json!({
            "name":"日报","prompt":"概括","sources":[folder],"output":folder,
            "frequency":"daily","time":"08:00","enabled":false,"range":"changes",
            "id":"","template":"custom","day":0,"model":""
        }))?;
        let id = save(store, task, None)?;
        let cancel = CancellationToken::new();
        let agent = Tasks {
            service: service.clone(),
            app: EventSink {
                owner: "desktop".into(),
                request_id: None,
                cancel: cancel.clone(),
                bus: service.events.clone(),
            },
            query_id: "test".into(),
            scope: vec![folder],
        };
        let tool = ExternalTool {
            server_name: "SAG Wiki".into(),
            name: "tasks".into(),
            confirmation: None,
            builtin: false,
            parallel: false,
            client_index: None,
        };
        let list = || agent.call(&tool, json!({"action":"list"}), &cancel);
        assert!(list().await?["tasks"][0].get("progress").is_none());
        claim(store, &id, false, None)?;
        let tracker = Tracker::start(&service, id.clone(), None)?;
        tracker.update(|p| {
            p.stage = "summarizing";
            p.model = "test".into();
            p.read = 259;
            p.total = 259;
            p.batch = 7;
            p.batches = 20;
            p.characters = 345;
        });
        let listed = list().await?;
        let p = &listed["tasks"][0]["progress"];
        assert_eq!(p["stage"], "summarizing");
        assert_eq!(p["model"], "test");
        assert!(p["elapsed"].is_number());
        assert_eq!(p["read"], 259);
        assert_eq!(p["total"], 259);
        assert_eq!(p["batch"], 7);
        assert_eq!(p["batches"], 20);
        assert_eq!(p["characters"], 345);
        tracker.update(|p| p.batch += 1);
        assert_eq!(list().await?["tasks"][0]["progress"]["batch"], 8);
        drop(tracker);
        store.connection().execute(
            "UPDATE scheduled_tasks SET status='complete' WHERE id=?",
            [&id],
        )?;
        assert!(list().await?["tasks"][0].get("progress").is_none());

        let file = output.join("日报 (2).md");
        let old = Path::new(&library).join("old.md");
        for (created, path) in [(1, &old), (2, &file)] {
            fs::write(path, "report")?;
            store.connection().execute(
                "INSERT INTO scheduled_results(path,task,title,created,excerpt) VALUES(?,?,'日报',?,'')",
                params![store::path_text(path)?,id,created],
            )?;
            store.connection().execute(
                "INSERT INTO scheduled_runs(task,started,elapsed_ms,status,report_created) VALUES(?,?,10,'complete',?)",
                params![id,created,created],
            )?;
        }
        let history = || agent.call(&tool, json!({"action":"history","id":id}), &cancel);
        let data = history().await?;
        assert_eq!(data["runs"][0]["report_path"], json!(file));
        assert!(data["runs"][1]["report_path"].is_null());
        let moved = output.join("moved.md");
        fs::rename(&file, &moved)?;
        assert!(history().await?["runs"][0]["report_path"].is_null());
        fs::rename(&moved, &file)?;
        store.connection().execute(
            "UPDATE scheduled_results SET dismissed=1 WHERE task=?",
            [&id],
        )?;
        assert!(history().await?["runs"][0]["report_path"].is_null());
        Ok(())
    }
}
