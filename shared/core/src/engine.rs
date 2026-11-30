//! The app's side of sidevoice-engine: what the page asks through the bridge (docs/BRIDGE.md → "The native engine"),
//! in the page's terms, answered by the engine (docs/ENGINES.md), and the engine itself, to load and run its models.
//!
//! The engine owns the catalogue it runs, the downloads (checked against their SHA-256), the build that runs here and
//! the models themselves. This module keeps what is the app's: the page's names for a build (catalogue model id +
//! engine id, which are the engine's model id and backend id), its install jobs (progress per job, cancel) and its
//! refusals (keyed, `error.rs`). Loading and running the models goes through the
//! engine itself (`NativeEngines::engine`): what is in memory is what its `LoadedModel`s hold.
//!
//! It always installs the build the page chose — model + build id (`Wanted`), or model + engine, or the build the
//! catalogue recommends here when the page names neither. Before it downloads anything it checks, at this trust
//! boundary, that the engine runs that build here; anything else is refused with a keyed `Error`, never replaced by
//! another build.
//!
//! The engine's futures run on the Tokio runtime whose handle `NativeEngines` is given; its own calls block on them,
//! so they are made off that runtime's worker threads (`spawn_blocking` in the app).

pub mod catalogs;
pub mod error;
mod jobs;
mod trial;

pub use catalogs::{CatalogView, CredentialRefusal, ReasonView, RecommendationView};
pub use error::Error;
pub use jobs::{Jobs, Progress};
/// The engine crate itself, for what the app hands it (`Credentials`) and the models it loads.
pub use sidevoice_engine;
use sidevoice_engine::{
    Accelerator, BundledCatalog, Cancel, CatalogSource, Credentials, Engine, Host, Languages, LocalModelInfo,
    MemoryObservation, ModelBuild, NativeHost, LOCAL_CATALOG,
};
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::Duration;

/// What a model does, as the settings window tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Task {
    Stt,
    Tts,
    Vad,
}

/// What `capabilities()` reports, for the page to resolve its offers from: `{runs: "native", os, arch, has,
/// memory_mb}`. `has` is the accelerators the engine can run a model on here, not every one the machine has: the page
/// offers a native build on what is in it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Device {
    pub runs: &'static str,
    pub os: String,
    pub arch: String,
    pub has: Vec<String>,
    pub memory_mb: Option<u64>,
}

/// Which build of a model an install is for, as the page names it: the build named (its catalogue id, `ModelBuild.id`),
/// which must be `engine`'s when that is named too; else the build for `engine`; else, with neither, the build the
/// catalogue recommends here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Wanted<'a> {
    pub build: Option<&'a str>,
    pub engine: Option<&'a str>,
}

/// A build on disk, as the page names it: catalogue model id + engine id.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Installed {
    pub model: String,
    pub engine: String,
}

/// What the engines take on disk.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OnDisk {
    /// Engine packages downloaded at run time: none now, the engine's backend is linked into the app.
    pub engines: Vec<PackageOnDisk>,
    pub builds: Vec<BuildOnDisk>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PackageOnDisk {
    pub engine: String,
    pub label: String,
    pub version: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct BuildOnDisk {
    pub model: String,
    pub label: String,
    pub engine: String,
    pub task: Task,
    /// What it downloaded.
    pub bytes: u64,
}

/// What `memory()` answers, both in MiB (2^20 bytes) and `None` when the OS does not say: the machine's memory (or its
/// cgroup's limit, if lower) and what the process may still allocate of it, as the engine's `MemoryObservation` gives
/// them. Zero is an answer, not a gap: where the OS keeps a budget for the process (iOS) it means that budget is spent,
/// and the machine's free memory is never put in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Memory {
    pub total_mb: Option<u64>,
    pub available_mb: Option<u64>,
}

/// Whether the app offers builds that run on `accelerator`: every one the engine runs here but Core ML, which the
/// app does not offer at all.
fn offered(accelerator: Accelerator) -> bool {
    accelerator != Accelerator::CoreMl
}

/// An accelerator as the page and the catalogue name it (`cpu`, `metal`, `remote`…).
pub fn accelerator_name(accelerator: Accelerator) -> String {
    match accelerator {
        Accelerator::Cpu => "cpu",
        Accelerator::Cuda => "cuda",
        Accelerator::Metal => "metal",
        Accelerator::Vulkan => "vulkan",
        Accelerator::WebGpu => "webgpu",
        Accelerator::Wasm => "wasm",
        _ => "unknown",
    }
    .to_string()
}

/// A build the page named, as the engine has it here: the engine's build of `model` on `engine` that runs here, and
/// what it is.
struct Located {
    model: String,
    engine: String,
    build: String,
    task: Task,
    installed: bool,
    download_bytes: u64,
}

/// For state every change leaves whole (one insert or removal at a time): a panic elsewhere does not spoil it.
fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn task_of(model: &LocalModelInfo) -> Task {
    let can = |capability| model.capabilities.contains(&capability);
    if can(sidevoice_engine::Capability::Stt) {
        Task::Stt
    } else if can(sidevoice_engine::Capability::Vad) {
        Task::Vad
    } else {
        Task::Tts
    }
}

pub struct NativeEngines {
    engine: Arc<Engine>,
    /// The host the engine runs on, for each key trial's own engine (`test_credential`).
    host: Arc<dyn Host>,
    runtime: tokio::runtime::Handle,
    /// What `capabilities()` reports.
    pub device: Device,
    /// One install at a time, as the page's jobs expect (docs/BRIDGE.md).
    installing: Mutex<()>,
}

impl NativeEngines {
    /// The engine with its bundled catalogue, its files in `root`, the keys of remote providers from `credentials`,
    /// its futures on `runtime`.
    pub fn new(
        root: impl Into<PathBuf>,
        credentials: impl Credentials + 'static,
        runtime: tokio::runtime::Handle,
    ) -> Result<Self, Error> {
        let host = NativeHost::new(root.into()).map_err(|e| error::internal(format!("the engine's storage: {e}")))?;
        Self::with(Box::new(host.with_credentials(credentials)), vec![Box::new(BundledCatalog)], runtime)
    }

    /// The engine on `host`, with the catalogue `sources` make.
    pub fn with(
        host: Box<dyn Host>,
        sources: Vec<Box<dyn CatalogSource>>,
        runtime: tokio::runtime::Handle,
    ) -> Result<Self, Error> {
        let host: Arc<dyn Host> = Arc::from(host);
        let capabilities = host.capabilities();
        let engine = Engine::new(Box::new(trial::Shared(Arc::clone(&host))), sources)
            .map_err(|e| error::internal(format!("the engine: {e}")))?;
        let models = runtime
            .block_on(engine.local_catalog().models(None))
            .map_err(|e| error::internal(format!("the engine: {e}")))?;
        let mut has = Vec::new();
        for build in models.iter().flat_map(|m| &m.builds) {
            if let (true, Some(accelerator)) = (build.available, build.accelerator.filter(|a| offered(*a))) {
                let name = accelerator_name(accelerator);
                if !has.contains(&name) {
                    has.push(name);
                }
            }
        }
        let device = Device {
            runs: "native",
            os: capabilities.os,
            arch: capabilities.arch,
            has,
            memory_mb: capabilities.memory_mb.map(u64::from),
        };
        Ok(NativeEngines { engine: Arc::new(engine), host, runtime, device, installing: Mutex::default() })
    }

    /// The engine itself, to load and run its models.
    pub fn engine(&self) -> Arc<Engine> {
        Arc::clone(&self.engine)
    }

    fn block_on<F: Future>(&self, future: F) -> F::Output {
        self.runtime.block_on(future)
    }

    /// Every model of the local catalogue, with its builds ranked here.
    pub fn models(&self) -> Result<Vec<LocalModelInfo>, Error> {
        self.block_on(self.engine.local_catalog().models(None))
            .map_err(|e| error::internal(format!("the engine's models: {e}")))
    }

    /// What the engine recommends here for speech to text and text to speech (sidevoice-engine's
    /// `LocalCatalog::recommend`), for a person whose transcription hears `stt` and whose voice says `tts` (BCP 47 tags;
    /// `None`, no language to prefer): for each, the model to start with and its build, and its list as it stands here.
    pub fn recommend(&self, stt: Option<String>, tts: Option<String>) -> Result<RecommendationView, Error> {
        // The rest defaulted, so a language the engine adds later (another capability's) needs no change here.
        #[allow(clippy::needless_update, reason = "every field is set today; the base keeps a later field defaulted")]
        let languages = Languages { stt, tts, ..Default::default() };
        self.block_on(self.engine.local_catalog().recommend(&languages))
            .map(|recommendation| catalogs::recommendation(&recommendation))
            .map_err(|e| error::internal(format!("the engine's recommendation: {e}")))
    }

    /// Every catalogue of the engine, the local one first, each with how it stands and every model it lists. One that
    /// cannot list its models (a provider with no key, one that refuses) has none, and its status says why: only the
    /// engine itself failing fails this.
    pub fn catalogs(&self) -> Result<Vec<CatalogView>, Error> {
        self.block_on(async {
            let mut views = Vec::new();
            for catalog in self.engine.catalogs() {
                let status = catalogs::status(&catalog.status().await);
                let models = if catalog.id() == LOCAL_CATALOG {
                    self.engine
                        .local_catalog()
                        .models(None)
                        .await
                        .map_err(|e| error::internal(format!("the engine's models: {e}")))?
                        .iter()
                        .map(catalogs::local_model)
                        .collect()
                } else {
                    catalog
                        .models(None)
                        .await
                        .unwrap_or_default()
                        .iter()
                        .map(|m| catalogs::remote_model(&**m))
                        .collect()
                };
                views.push(CatalogView {
                    id: catalog.id().to_string(),
                    name: catalog.name().map(str::to_string),
                    status,
                    models,
                });
            }
            Ok::<_, Error>(views)
        })
    }

    /// Reads provider `id`'s catalogue again now, past any listing kept, with the key the host has for it: after the
    /// page set or cleared it, or when the page asks the provider again (`host.engine.refresh`).
    pub fn refresh(&self, id: &str) -> Result<(), Error> {
        let catalog = self.engine.catalog(id).map_err(|_| error::catalog_not_found(id))?;
        self.block_on(catalog.refresh());
        Ok(())
    }

    /// Asks provider `id` with `key` in place of the key the host keeps, and keeps nothing of it: what its catalogue
    /// says against that key (its reason: `credential-rejected`, `listing-not-permitted`, `provider-unreachable`, …,
    /// with the provider's own words made safe: [`CredentialRefusal::new`]), or `None` when the provider lists with it.
    /// The listing is an engine's of its own, over the same host with `key` as its only key (`trial.rs`): this engine's
    /// listings, and the key it hands a provider, are the kept key's throughout, whatever runs at the same time.
    /// `catalog_not_found` for an id that is not a provider's.
    pub fn test_credential(&self, id: &str, key: &str) -> Result<Option<CredentialRefusal>, Error> {
        if id == LOCAL_CATALOG {
            return Err(error::catalog_not_found(id));
        }
        self.engine.catalog(id).map_err(|_| error::catalog_not_found(id))?;
        let trial = Engine::new(Box::new(trial::Trial::new(Arc::clone(&self.host), id, key)), Vec::new())
            .map_err(|e| error::internal(format!("the engine: {e}")))?;
        let catalog = trial.catalog(id).map_err(|_| error::catalog_not_found(id))?;
        let status = catalogs::status(&self.block_on(catalog.refresh()));
        Ok(status.reason.map(|reason| CredentialRefusal::new(reason, status.detail.as_deref(), key)))
    }

    /// The build of `model` the page asks for (`wanted`), if the engine can run it on this device: an engine compiled
    /// into this app, a model of its catalogue with that build, and that build runnable here (an accelerator, the
    /// model's memory).
    fn locate(&self, model_id: &str, wanted: Wanted<'_>) -> Result<Located, Error> {
        if let Some(engine_id) = wanted.engine {
            self.compiled(engine_id)?;
        }
        let models = self.models()?;
        let model = models.iter().find(|m| m.id == model_id).ok_or_else(|| error::model_unknown(model_id))?;
        let build_id = match (wanted.build, wanted.engine) {
            (None, Some(engine_id)) => return Self::located(model, engine_id),
            (Some(build_id), _) => build_id,
            // Neither: the build the catalogue recommends here (its first that runs here, on an accelerator the app
            // offers), else its first, which says why it does not run.
            (None, None) => {
                let mut builds = model.builds.iter();
                match builds.clone().find(|b| b.available && b.accelerator.is_some_and(offered)).or(builds.next()) {
                    Some(build) => build.id.as_str(),
                    None => return Err(error::build_missing(model_id, "this device")),
                }
            }
        };
        let build =
            model.builds.iter().find(|b| b.id == build_id).ok_or_else(|| error::build_missing(model_id, build_id))?;
        // A build named with an engine is that engine's: never another's run in its place.
        if wanted.engine.is_some_and(|engine_id| engine_id != build.backend) {
            return Err(error::build_missing(model_id, wanted.engine.unwrap_or_default()));
        }
        self.compiled(&build.backend)?;
        Self::fit(model, build)
    }

    /// Refused unless `engine_id` is an engine compiled into this app.
    fn compiled(&self, engine_id: &str) -> Result<(), Error> {
        if self.engine.backends().iter().any(|backend| backend.id == engine_id) {
            Ok(())
        } else {
            Err(error::engine_unsupported(engine_id))
        }
    }

    fn located(model: &LocalModelInfo, engine_id: &str) -> Result<Located, Error> {
        let mut builds =
            model.builds.iter().filter(|b| b.backend == engine_id && b.accelerator.is_none_or(offered)).peekable();
        let first = *builds.peek().ok_or_else(|| error::build_missing(&model.id, engine_id))?;
        Self::fit(model, builds.find(|b| b.available).unwrap_or(first))
    }

    /// `build` of `model`, if it runs here: available, on an accelerator the app offers.
    fn fit(model: &LocalModelInfo, build: &ModelBuild) -> Result<Located, Error> {
        if !build.available || !build.accelerator.is_some_and(offered) {
            let memory = build.reasons.iter().find(|r| r.code == "memory");
            return Err(match memory.and_then(|r| Some((r.needs?, r.has?))) {
                Some((needs, has)) => error::model_needs_memory(&model.id, needs.into(), has.into()),
                None => error::build_unfit(&model.id, &build.backend, build.reasons.first().map(|r| r.code)),
            });
        }
        Ok(Located {
            model: model.id.clone(),
            engine: build.backend.clone(),
            build: build.id.clone(),
            task: task_of(model),
            installed: build.installed,
            download_bytes: build.download_bytes,
        })
    }

    /// Every build the engine can run here whose files are all on disk, as the page names it.
    pub fn installed(&self) -> Result<Vec<Installed>, Error> {
        let mut installed: Vec<Installed> = Vec::new();
        for l in self.runnable()?.into_iter().filter(|l| l.installed) {
            // Two builds of a model for one engine on disk are one entry as the page names them.
            if !installed.iter().any(|i| i.model == l.model && i.engine == l.engine) {
                installed.push(Installed { model: l.model, engine: l.engine });
            }
        }
        Ok(installed)
    }

    /// Every build the engine can run here, in catalogue order: each of them, not only the one an install by engine
    /// would choose, so a build installed by its id is listed too.
    fn runnable(&self) -> Result<Vec<Located>, Error> {
        let backends = self.engine.backends();
        let models = self.models()?;
        Ok(models
            .iter()
            .flat_map(|m| {
                m.builds
                    .iter()
                    .filter(|b| backends.iter().any(|backend| backend.id == b.backend))
                    .filter_map(|b| Self::fit(m, b).ok())
            })
            .collect())
    }

    /// The model builds on disk, with the bytes each downloaded.
    pub fn on_disk(&self) -> Result<OnDisk, Error> {
        let builds = self
            .runnable()?
            .into_iter()
            .filter(|l| l.installed)
            .map(|l| BuildOnDisk {
                label: l.model.clone(),
                model: l.model,
                engine: l.engine,
                task: l.task,
                bytes: l.download_bytes,
            })
            .collect();
        Ok(OnDisk { engines: Vec::new(), builds })
    }

    /// Downloads what the build of `model` the page asks for (`wanted`) needs — whatever of it is missing — reporting
    /// (done, total) bytes. The first report, `(0, total)`, comes once this install holds the install lock.
    pub fn install(
        &self,
        model_id: &str,
        wanted: Wanted<'_>,
        progress: &mut (dyn FnMut(u64, u64) + Send),
    ) -> Result<(), Error> {
        let progress = Mutex::new(progress);
        let held = self.install_lock(&|| false)?;
        self.install_until(&held, model_id, wanted, &|done, total| (guard(&progress))(done, total), &|| false)
            .map(|_| ())
    }

    /// The install lock, one install at a time, waited for until `stop` says so (`install_cancelled`).
    fn install_lock(&self, stop: &dyn Fn() -> bool) -> Result<MutexGuard<'_, ()>, Error> {
        loop {
            if stop() {
                return Err(error::install_cancelled());
            }
            match self.installing.try_lock() {
                Ok(held) => return Ok(held),
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(50)),
                Err(TryLockError::Poisoned(_)) => return Err(error::internal("a lock was poisoned")),
            }
        }
    }

    /// `install`, under the install lock (`_held`), stopped with `install_cancelled` as soon as `stop` says so,
    /// wherever the download is, waiting on the network included (the download is dropped, and the engine keeps
    /// nothing half downloaded). Answers what it downloaded.
    fn install_until(
        &self,
        _held: &MutexGuard<'_, ()>,
        model_id: &str,
        wanted: Wanted<'_>,
        progress: &(dyn Fn(u64, u64) + Sync),
        stop: &dyn Fn() -> bool,
    ) -> Result<Downloaded, Error> {
        // Asked under the lock: an install ahead of this one may have put it on disk.
        let located = self.locate(model_id, wanted)?;
        let engine_id = located.engine.as_str();
        if located.installed {
            progress(0, 0);
            return Ok(Downloaded::Nothing);
        }
        let total = located.download_bytes;
        progress(0, total);
        let bytes = Bytes::default();
        let sink = |report: sidevoice_engine::Progress| progress(guard(&bytes.0).add(report).min(total), total);
        let cancel = Cancel::new();
        let install = self.engine.install(model_id, Some(&located.build), &sink, &cancel);
        let stopped = async {
            while !stop() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        self.block_on(async {
            tokio::select! {
                result = install => result.map_err(|e| error::engine_failed(e, model_id, engine_id)),
                () = stopped => Err(error::install_cancelled()),
            }
        })?;
        progress(total, total);
        Ok(Downloaded::Build(located.build))
    }

    /// Undoes what a cancelled job downloaded: removes the build it installed, and only that one (another build of the
    /// model stays), or says why removing failed. Only under the install lock (`_held`), the one the job downloaded
    /// under.
    fn roll_back(&self, _held: &MutexGuard<'_, ()>, model_id: &str, engine_id: &str, downloaded: Downloaded) -> Error {
        match downloaded {
            Downloaded::Nothing => error::install_cancelled(),
            Downloaded::Build(build) => match self.block_on(self.engine.uninstall(model_id, Some(&build))) {
                Ok(()) => error::install_cancelled(),
                Err(failed) => error::install_cancel_failed(failed, model_id, engine_id),
            },
        }
    }

    /// `install` as the page's job `job`: known to `jobs` until it ends — its progress once it starts, cancellable
    /// throughout (`Jobs::cancel`). The build is chosen first: one that does not run here is refused at once, and the
    /// job reports the engine of the build it installs. A cancel the job accepted wins: one that lands after the download ended removes
    /// the build this job installed, and only it, so a cancelled install leaves nothing of it to load (sidevoice-core#21
    /// review R04). A removal that fails is said (`install_cancel_failed`), never hidden.
    #[tracing::instrument(skip_all, name = "model_install", fields(job = crate::logging::client_id(job), model = crate::logging::client_id(model_id)))]
    pub fn install_job(&self, jobs: &Jobs, job: &str, model_id: &str, wanted: Wanted<'_>) -> Result<(), Error> {
        let chosen = match self.locate(model_id, wanted) {
            Ok(chosen) => chosen,
            // Refused as it arrives, and ended for a cancel that comes after; one that came first wins.
            Err(refusal) => {
                jobs.begin(job, model_id, wanted.engine.unwrap_or_default());
                // False when the job was cancelled before it got here, or since.
                return Err(if jobs.finish(job) { refusal } else { error::install_cancelled() });
            }
        };
        let (engine_id, wanted) = (chosen.engine.as_str(), Wanted { build: Some(&chosen.build), engine: None });
        if !jobs.begin(job, model_id, engine_id) {
            return Err(error::install_cancelled());
        }
        let stop = || jobs.cancelled(job);
        // The install lock is held until the job has ended, its roll-back included: no other install can put another
        // build of the model on disk between what this job saw before downloading and the removal a late cancel makes.
        let (held, result) = match self.install_lock(&stop) {
            Ok(held) => {
                let result =
                    self.install_until(&held, model_id, wanted, &|done, total| jobs.set(job, done, total), &stop);
                (Some(held), result)
            }
            Err(error) => (None, Err(error)),
        };
        match (result, jobs.finish(job)) {
            (result, true) => result.map(|_| ()),
            (Ok(downloaded), false) => match &held {
                Some(held) => Err(self.roll_back(held, model_id, engine_id, downloaded)),
                None => Err(error::install_cancelled()),
            },
            // Whatever the transport said after the cancel, the page asked to stop: a cancel, never a failure
            // (sidevoice-core#21 review N04).
            (Err(_), false) => Err(error::install_cancelled()),
        }
    }

    /// Takes `model` off this device: every build of it, each file another installed build does not share (the
    /// engine's `uninstall(model, None)`). A build that is not on disk is left as it is, so removing a model that is not
    /// installed does nothing. Refused `model_installing` while an install job of the model is waiting or running (the
    /// page cancels it first: `Jobs::cancel`), and, from the engine, `model_in_use` while the voice call holds a build
    /// of it in memory and `model_unknown` for a model its catalogue does not list.
    ///
    /// It runs under the install lock, so no install puts a build of the model on disk while it removes, and waits for
    /// the install ahead of it to end (the engine itself waits for the installs and loads in progress).
    pub fn uninstall(&self, jobs: &Jobs, model_id: &str) -> Result<(), Error> {
        if jobs.installing(model_id) {
            return Err(error::model_installing(model_id));
        }
        let _held = self.install_lock(&|| false)?;
        // Asked again under the lock: a job of the model that arrived meanwhile is waiting for it.
        if jobs.installing(model_id) {
            return Err(error::model_installing(model_id));
        }
        self.block_on(self.engine.uninstall(model_id, None)).map_err(|e| error::uninstall_refused(e, model_id))
    }

    /// This machine's memory and what is available of it now: the engine's `MemoryObservation`, as it gives it.
    pub fn memory(&self) -> Memory {
        Memory { total_mb: self.device.memory_mb, available_mb: MemoryObservation::now().available_mb.map(u64::from) }
    }
}

/// What an install put on disk: nothing (the build was there already), or the build it downloaded.
#[derive(Debug, Clone, PartialEq)]
enum Downloaded {
    Nothing,
    Build(String),
}

/// The bytes an install has downloaded so far, from the engine's reports: the files it finished, and the one it is
/// downloading.
#[derive(Default)]
struct Bytes(Mutex<BytesState>);

#[derive(Default)]
struct BytesState {
    finished: u64,
    files_done: usize,
    current: u64,
}

impl BytesState {
    fn add(&mut self, report: sidevoice_engine::Progress) -> u64 {
        if report.done > self.files_done {
            self.files_done = report.done;
            self.finished += self.current;
            self.current = 0;
        }
        if report.received > 0 {
            self.current = report.received;
        }
        self.finished + self.current
    }
}

#[cfg(test)]
mod tests;
