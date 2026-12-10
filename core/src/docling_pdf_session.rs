//! One local PDF owns one supervised converter, released at document end.
use super::*;
use crate::docling_worker::{ImageOutcome, SpawnSpec, Worker};
use std::{sync::RwLockReadGuard, time::Instant};

pub(crate) struct PdfSession<'a> {
    docling: &'a Docling,
    runtime: sag_protocol::runtime::RuntimeSettings,
    worker: Mutex<Option<Worker>>,
    // Picture export is chosen when the worker starts, so it must be known here.
    pictures: bool,
    // Keep the selected component installed until its last segment finishes.
    _usage: RwLockReadGuard<'a, ()>,
}

impl<'a> PdfSession<'a> {
    pub(super) fn new(
        docling: &'a Docling,
        runtime: &sag_protocol::runtime::RuntimeSettings,
        pictures: bool,
    ) -> Self {
        Self {
            docling,
            runtime: runtime.clone(),
            worker: Mutex::new(None),
            pictures,
            _usage: docling.usage.read().unwrap(),
        }
    }

    /// Called by the owning local worker between requests when another document
    /// holds a required part and may itself need this worker's memory reservation.
    pub(crate) fn release_idle_model(&self) {
        self.worker.lock().unwrap().take();
    }

    pub(crate) fn convert(
        &self,
        source: &Path,
        output: &Path,
        cancel: &(impl Fn() -> bool + Sync),
    ) -> Result<()> {
        self.convert_with_figures(source, output, cancel, None, 0)
    }

    /// The same session, also exporting the pictures of the segment.
    pub(crate) fn convert_with_figures(
        &self,
        source: &Path,
        output: &Path,
        cancel: &(impl Fn() -> bool + Sync),
        figures: Option<&std::sync::Arc<crate::figures::FigureCollector>>,
        page_offset: u32,
    ) -> Result<()> {
        self.docling.convert_docling_runtime(
            source,
            output,
            &self.runtime,
            cancel,
            None,
            Some(self),
            figures,
            page_offset,
        )
    }

    pub(super) fn convert_raw(
        &self,
        source: &Path,
        output: &Path,
        figures_dir: Option<&Path>,
        deadline: Instant,
        cancel: &dyn Fn() -> bool,
    ) -> Result<ImageOutcome> {
        // External/legacy CLI installations retain their existing one-shot path.
        let Ok(component) =
            crate::docling_component::active_for(&self.docling.home, DoclingProfile::Documents)
        else {
            return Ok(ImageOutcome::Fallback);
        };
        let mut worker = self.worker.lock().unwrap();
        let exited = match worker.as_mut() {
            Some(worker) => !worker.is_running()?,
            None => false,
        };
        if exited {
            *worker = None;
        }
        if worker.is_none() {
            let mut runner = tempfile::NamedTempFile::new()?;
            runner.write_all(RUNNER.as_bytes())?;
            runner.flush()?;
            let runner = runner.into_temp_path();
            let mut command = self.docling.runtime_command(&component, &runner);
            command
                .arg("--pdf-worker")
                .arg("--artifacts-path")
                .arg(&component.models)
                .args(self.pictures.then_some("--pictures").into_iter())
                .env(
                    "SAG_CONVERSION_SETTINGS",
                    serde_json::to_string(&self.runtime)?,
                );
            let (_, bytes, _) = crate::docling_budget::resource_summary(&self.runtime)
                .map_err(anyhow::Error::msg)?;
            let permit = crate::docling_budget::acquire_bytes_with_runtime(
                bytes,
                &self.runtime,
                cancel,
                deadline,
            )?;
            *worker = Some(Worker::spawn(
                SpawnSpec {
                    command,
                    runner,
                    runtime_root: component.root,
                    permit,
                    runtime: self.runtime.clone(),
                },
                deadline,
                cancel,
            )?);
        }
        let result = worker
            .as_mut()
            .unwrap()
            .convert_with_figures(source, output, figures_dir, deadline, cancel);
        if result.is_err() || matches!(result, Ok(ImageOutcome::Fallback)) {
            // Release the reservation before the alternate backend may acquire it.
            *worker = None;
        }
        result
    }
}
