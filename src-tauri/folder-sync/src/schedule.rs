use super::*;

#[derive(Clone, Default, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Plan {
    pub paused: bool,
    pub manual: bool,
    pub recovery_due: bool,
    pub last: Option<i64>,
    pub next: Option<i64>,
    pub report: Option<Report>,
    pub error: Option<String>,
    pub waiting: bool,
    pub queue: Vec<String>,
    retry: Option<i64>,
}
#[derive(Clone, Serialize, Debug, Default)]
pub struct Progress {
    pub sid: String,
    pub stage: String,
    pub path: String,
    pub done: usize,
    pub total: usize,
}
#[derive(Default)]
pub(super) struct Transfer {
    progress: Progress,
    interrupted: bool,
}

impl FolderSync {
    pub fn with_progress(mut self, notify: impl Fn(Progress) + Send + Sync + 'static) -> Self {
        self.notify = Some(Box::new(notify));
        self
    }
    fn changed(&self, sid: &str) {
        self.event(sid, "changed", "");
    }
    pub(super) fn event(&self, sid: &str, stage: &str, path: &str) {
        if let Some(notify) = &self.notify {
            notify(Progress {
                sid: sid.into(),
                stage: stage.into(),
                path: path.into(),
                ..Default::default()
            });
        }
    }
    pub fn start_background(
        self: &std::sync::Arc<Self>,
        running: impl Fn() -> bool + Send + Sync + 'static,
    ) {
        use std::{
            sync::Arc,
            thread,
            time::{Duration, Instant},
        };
        let running = Arc::new(running);
        let c = self.clone();
        let watch = running.clone();
        thread::spawn(move || {
            while watch() {
                match c.monitor() {
                    Ok(mut monitor) => {
                        while watch() {
                            match monitor.poll() {
                                Ok(changes) => {
                                    for sid in changes {
                                        c.changed(&sid)
                                    }
                                }
                                Err(e) => {
                                    eprintln!("Private folder watch: {e}");
                                    break;
                                }
                            }
                            thread::sleep(Duration::from_secs(2));
                        }
                    }
                    Err(e) => eprintln!("Private folder watch: {e}"),
                }
                thread::sleep(Duration::from_secs(30));
            }
        });
        let c = self.clone();
        thread::spawn(move || {
            let mut verify = Instant::now();
            let mut clean = Instant::now() + Duration::from_secs(86400);
            while running() {
                let now = Instant::now();
                match c.background_round(now >= verify) {
                    Ok(changes) => {
                        for sid in changes {
                            c.changed(&sid)
                        }
                    }
                    Err(e) => eprintln!("Private folder schedule: {e}"),
                }
                if now >= verify {
                    verify = now + Duration::from_secs(3600)
                }
                if now >= clean {
                    if let Err(e) = c.cleanup() {
                        eprintln!("Private folder history cleanup: {e}")
                    }
                    clean = now + Duration::from_secs(86400);
                }
                thread::sleep(Duration::from_secs(15));
            }
        });
    }
    pub fn progress(&self, sid: &str) -> Option<Progress> {
        self.running
            .lock()
            .unwrap()
            .get(sid)
            .map(|t| t.progress.clone())
    }
    pub(super) fn step(
        &self,
        sid: &str,
        stage: &str,
        path: &str,
        done: usize,
        total: usize,
    ) -> Result<()> {
        let p = Progress {
            sid: sid.into(),
            stage: stage.into(),
            path: path.into(),
            done,
            total,
        };
        if let Some(current) = self.running.lock().unwrap().get_mut(sid) {
            current.progress = p.clone();
        }
        if let Some(notify) = &self.notify {
            notify(p)
        }
        // Avoid loading the entire encrypted file queue at every part boundary.
        ensure!(
            !self
                .running
                .lock()
                .unwrap()
                .get(sid)
                .is_some_and(|t| t.interrupted),
            "paused"
        );
        Ok(())
    }
    #[cfg(debug_assertions)]
    pub fn with_clock(mut self, clock: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }
    pub fn plan(&self, sid: &str) -> Result<Plan> {
        let blob: Option<Vec<u8>> = self
            .conn()?
            .query_row("SELECT data FROM plans WHERE sid=?", [sid], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(match blob {
            Some(raw) => {
                serde_json::from_slice(&unseal(&self.local, &format!("plan/{sid}"), &raw)?)?
            }
            None => Plan::default(),
        })
    }
    pub(super) fn change_plan(&self, sid: &str, change: impl FnOnce(&mut Plan)) -> Result<Plan> {
        let _lock = self.plans.lock().unwrap();
        let mut p = self.plan(sid)?;
        change(&mut p);
        p.next = if p.manual || p.paused || p.report.as_ref().is_some_and(|r| r.review.is_some()) {
            None
        } else {
            p.retry.or_else(|| p.last.map(|t| t + 3600))
        };
        let data = seal(
            &self.local,
            &format!("plan/{sid}"),
            &serde_json::to_vec(&p)?,
        )?;
        self.conn()?.execute(
            "INSERT OR REPLACE INTO plans VALUES (?,?)",
            params![sid, data],
        )?;
        Ok(p)
    }
    pub fn configure(&self, sid: &str, manual: bool, paused: bool) -> Result<Plan> {
        self.read(sid)?;
        let mut active = self.running.lock().unwrap();
        let plan = self.change_plan(sid, |p| {
            p.paused = paused;
            p.manual = manual;
        })?;
        if let Some(t) = active.get_mut(sid) {
            t.interrupted |= paused;
        }
        Ok(plan)
    }
    pub fn missing(&self, sid: &str) -> Result<bool> {
        let r = self.read(sid)?;
        Ok(r.info.path.is_some() && r.check_root().is_err())
    }
    pub fn available(&self) -> Result<Vec<String>> {
        let mut out = Vec::new();
        for s in self.spaces()? {
            let plan = self.plan(&s.sid)?;
            if !plan.paused
                && !plan.report.is_some_and(|r| r.review.is_some())
                && plan.error.as_deref() != Some("access_required")
                && self.progress(&s.sid).is_none()
                && s.path.is_some()
                && self.read(&s.sid)?.check_root().is_ok()
            {
                out.push(s.sid)
            }
        }
        Ok(out)
    }
    pub fn due(&self) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let now = (self.clock)();
        for sid in self.available()? {
            let plan = self.plan(&sid)?;
            if !plan.manual
                && (plan.next.is_some_and(|t| t <= now)
                    || plan.last.is_none() && plan.next.is_none() && plan.report.is_none())
            {
                out.push(sid)
            }
        }
        Ok(out)
    }
    /// Process due folders once, and periodically verify membership even for paused receivers.
    pub fn background_round(&self, verify: bool) -> Result<Vec<String>> {
        let due = self.due()?;
        let mut changed = Vec::new();
        for space in self.spaces()? {
            let sid = space.sid;
            if self.progress(&sid).is_some() {
                continue;
            }
            if due.contains(&sid) {
                match self.sync(&sid) {
                    Ok(_) => {}
                    Err(e) if e.to_string() == "already_running" || e.to_string() == "paused" => {
                        continue
                    }
                    Err(e) => {
                        // Transfer errors are written to the individual plan by execute().
                        if self.plan(&sid)?.error.as_deref() != Some(&e.to_string()) {
                            return Err(e);
                        }
                    }
                }
                changed.push(sid);
            } else if verify {
                let before = self.plan(&sid)?;
                match self.status(&sid) {
                    Err(e) => {
                        self.change_plan(&sid, |p| p.error = Some(e.to_string()))?;
                    }
                    Ok(_)
                        if matches!(
                            before.error.as_deref(),
                            Some("access_required" | "relay_offline")
                        ) =>
                    {
                        self.change_plan(&sid, |p| p.error = None)?;
                    }
                    Ok(_) => {}
                }
                let after = self.plan(&sid)?;
                if before.error != after.error || before.recovery_due != after.recovery_due {
                    changed.push(sid);
                }
            }
        }
        Ok(changed)
    }
    pub fn sync(&self, sid: &str) -> Result<Report> {
        self.execute(sid, None)
    }
    pub fn confirm_deletions(&self, sid: &str, token: &str) -> Result<Report> {
        self.execute(sid, Some(deletions::Confirmation { token, keep: false }))
    }
    pub fn keep_missing(&self, sid: &str, token: &str) -> Result<Report> {
        self.execute(sid, Some(deletions::Confirmation { token, keep: true }))
    }
    fn execute(
        &self,
        sid: &str,
        confirmation: Option<deletions::Confirmation<'_>>,
    ) -> Result<Report> {
        if let Some(decision) = confirmation {
            ensure!(
                self.plan(sid)?
                    .report
                    .and_then(|r| r.review)
                    .is_some_and(|r| r.token == decision.token && (!decision.keep || r.uncertain)),
                "review_changed"
            );
        }
        {
            let mut running = self.running.lock().unwrap();
            ensure!(!self.plan(sid)?.paused, "paused");
            ensure!(!running.contains_key(sid), "already_running");
            running.insert(sid.to_owned(), Transfer::default());
        }
        let result =
            self.step(sid, "scan", "", 0, 0)
                .and_then(|_| match self.run(sid, confirmation) {
                    Err(e) if confirmation.is_none() && e.to_string() == "snapshot_changed" => {
                        self.run(sid, None)
                    }
                    other => other,
                });
        let time = (self.clock)();
        let recorded = self.change_plan(sid, |plan| match &result {
            Ok(report) => {
                plan.report = Some(report.clone());
                plan.error = None;
                plan.retry = None;
                if report.review.is_none() {
                    plan.last = Some(time);
                    plan.waiting = false;
                    plan.queue.clear();
                }
            }
            Err(e) if e.to_string() == "paused" => {
                plan.error = None;
                plan.waiting = true;
                plan.retry = Some(time);
            }
            Err(e) => {
                plan.error = Some(e.to_string());
                plan.retry = Some(time + 300);
            }
        });
        self.running.lock().unwrap().remove(sid);
        self.event(sid, "done", "");
        recorded?;
        result
    }
}
