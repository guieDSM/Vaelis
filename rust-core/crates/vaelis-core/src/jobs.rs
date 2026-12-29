use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{Builder, JoinHandle},
    time::{Duration, Instant},
};
use vaelis_engine::{Engines, prepare_probe};
use vaelis_ipc::{Event, Level, Log};
use vaelis_model::*;
use vaelis_storage::Store;

type Flag = Arc<AtomicBool>;
type SourceKey = (bool, Id);
const RETRY: Duration = Duration::from_secs(300);
const MAX_DOWNLOADS: usize = 3;

struct Fetch {
    id: u64,
    key: SourceKey,
    cancel: Flag,
    worker: JoinHandle<Result<Fetched>>,
}

struct Install {
    id: u64,
    cancel: Flag,
    worker: JoinHandle<Result<vaelis_engine::PendingRuleSet>>,
}
enum Fetched {
    Servers(Vec<Profile>, Quota),
    Route(Box<Route>),
}

struct SpeedJob {
    id: u64,
    profile: Id,
    cancel: Flag,
    samples: std::sync::mpsc::Receiver<SpeedSample>,
    worker: JoinHandle<Result<()>>,
}

fn compare(
    include_direct: bool,
    cancel: &AtomicBool,
    mut measure: impl FnMut(SpeedPhase) -> SpeedSample,
    mut emit: impl FnMut(SpeedSample),
) -> Result<()> {
    for phase in [SpeedPhase::Direct, SpeedPhase::Vpn] {
        if phase == SpeedPhase::Direct && !include_direct {
            continue;
        }
        if cancel.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        let sample = measure(phase);
        if cancel.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        emit(sample);
    }
    Ok(())
}

struct Batch {
    route: Option<vaelis_engine::ProbeRoute>,
    id: u64,
    cancel: Flag,
    queue: VecDeque<Id>,
    running: Vec<(Id, JoinHandle<TestResult>)>,
    kind: TestKind,
    url: Option<Secret>,
    settings: Settings,
    tested_url_profiles: Vec<Id>,
    error: Option<Error>,
}

struct Sweep {
    id: u64,
    selector: Id,
    members: Vec<Id>,
    complete: bool,
    cancel: Flag,
    worker: JoinHandle<Result<Vec<(Id, u32)>>>,
}

struct UpdateCheckJob {
    id: u64,
    cancel: Flag,
    worker: JoinHandle<Result<UpdateInfo>>,
}

struct UpdateDownloadJob {
    id: u64,
    cancel: Flag,
    worker: JoinHandle<Result<UpdatePackage>>,
}

#[derive(Default)]
pub(crate) struct Jobs {
    next: u64,
    downloads: Vec<Fetch>,
    install: Option<Install>,
    tests: Option<Batch>,
    speed: Option<SpeedJob>,
    sweep: Option<Sweep>,
    update_check: Option<UpdateCheckJob>,
    update_download: Option<UpdateDownloadJob>,
    attempts: HashMap<SourceKey, Instant>,
}

fn log(message: Log, error: Option<Error>) -> Event {
    Event::Log {
        at: now(),
        level: if error.is_some() {
            Level::Warn
        } else {
            Level::Info
        },
        message,
        code: error,
    }
}

impl Jobs {
    fn id(&mut self) -> Result<u64> {
        self.next = self.next.checked_add(1).ok_or(Error::LimitExceeded)?;
        Ok(self.next)
    }
    pub fn busy(&self) -> bool {
        self.speed.is_some()
            || self.tests.is_some()
            || self.download_count() != 0
            || self.sweep.is_some()
    }

    pub fn has_pending(&self) -> bool {
        self.busy() || self.update_check.is_some() || self.update_download.is_some()
    }

    fn download_count(&self) -> usize {
        self.downloads.len() + usize::from(self.install.is_some())
    }

    pub fn install(
        &mut self,
        engines: &Engines,
        source: RuleSetSource,
        digest: String,
    ) -> Result<u64> {
        RuleSet::managed_file(&digest)?;
        if self.install.is_some() || self.download_count() >= MAX_DOWNLOADS {
            return Err(Error::Busy);
        }
        match &source {
            RuleSetSource::Https(url) => {
                remote_url(&url.0)?;
            }
            RuleSetSource::Base64(data) if data.0.is_empty() || data.0.len() > MAX_DOCUMENT => {
                return Err(Error::LimitExceeded);
            }
            RuleSetSource::Base64(_) => (),
        }
        let id = self.id()?;
        let engines = engines.clone();
        let cancel = Flag::default();
        let flag = cancel.clone();
        let worker = Builder::new()
            .name("rule-set".into())
            .spawn(move || engines.stage_rule_set(source, digest, &flag))
            .map_err(|_| Error::Unavailable)?;
        self.install = Some(Install { id, cancel, worker });
        Ok(id)
    }

    pub fn protect_tests(&self, protected: &mut HashSet<Id>) {
        if let Some(job) = &self.speed {
            protected.insert(job.profile);
        }
        if let Some(t) = &self.tests {
            protected.extend(t.queue.iter().copied());
            protected.extend(t.running.iter().map(|(id, _)| *id));
            protected.extend(t.tested_url_profiles.iter().copied());
        }
    }
    pub fn available(&self, route: bool, id: Id) -> Result<()> {
        if self.downloads.iter().any(|f| f.key == (route, id)) {
            return Err(Error::Busy);
        }
        Ok(())
    }
    pub fn allow_profiles(&self, db: &Store, ids: &[Id]) -> Result<()> {
        if self.downloads.iter().any(|f| !f.key.0) {
            for &id in ids {
                self.available(false, db.profile_group(id)?)?;
            }
        }
        Ok(())
    }
    pub fn cancel(&self, id: u64) -> Result<()> {
        let flag = self
            .downloads
            .iter()
            .find(|f| f.id == id)
            .map(|f| &f.cancel)
            .or_else(|| {
                self.install
                    .as_ref()
                    .filter(|f| f.id == id)
                    .map(|f| &f.cancel)
            })
            .or_else(|| {
                self.sweep
                    .as_ref()
                    .filter(|t| t.id == id)
                    .map(|t| &t.cancel)
            })
            .or_else(|| {
                self.speed
                    .as_ref()
                    .filter(|s| s.id == id)
                    .map(|s| &s.cancel)
            })
            .or_else(|| {
                self.tests
                    .as_ref()
                    .filter(|t| t.id == id)
                    .map(|t| &t.cancel)
            })
            .or_else(|| {
                self.update_check
                    .as_ref()
                    .filter(|u| u.id == id)
                    .map(|u| &u.cancel)
            })
            .or_else(|| {
                self.update_download
                    .as_ref()
                    .filter(|u| u.id == id)
                    .map(|u| &u.cancel)
            })
            .ok_or(Error::NotFound)?;
        flag.store(true, Ordering::Release);
        Ok(())
    }

    pub fn check_update(&mut self, prerelease: bool, prefer_installer: bool) -> Result<u64> {
        if self.update_check.is_some() {
            return Err(Error::Busy);
        }
        let id = self.id()?;
        let cancel = Flag::default();
        let flag = cancel.clone();
        let worker = Builder::new()
            .name("update-check".into())
            .spawn(move || {
                vaelis_net::update::check_update(
                    vaelis_net::update::CURRENT_VERSION,
                    prerelease,
                    prefer_installer,
                    &flag,
                )
            })
            .map_err(|_| Error::Unavailable)?;
        self.update_check = Some(UpdateCheckJob { id, cancel, worker });
        Ok(id)
    }

    pub fn download_update(
        &mut self,
        dir: &vaelis_sys::StateDir,
        prerelease: bool,
        prefer_installer: bool,
    ) -> Result<u64> {
        if self.update_download.is_some() {
            return Err(Error::Busy);
        }
        let dest = dir.update_store()?;
        let id = self.id()?;
        let cancel = Flag::default();
        let flag = cancel.clone();
        let worker = Builder::new()
            .name("update-download".into())
            .spawn(move || {
                vaelis_net::update::download_verified(
                    &dest,
                    vaelis_net::update::CURRENT_VERSION,
                    prerelease,
                    prefer_installer,
                    &flag,
                )
            })
            .map_err(|_| Error::Unavailable)?;
        self.update_download = Some(UpdateDownloadJob { id, cancel, worker });
        Ok(id)
    }

    pub fn stop_recheck(&self) {
        if let Some(sweep) = &self.sweep {
            sweep.cancel.store(true, Ordering::Release);
        }
    }

    pub fn recheck(
        &mut self,
        task: vaelis_engine::Recheck,
        selector: Id,
        members: &[Id],
        complete: bool,
    ) -> Result<u64> {
        if self.speed.is_some() || self.sweep.is_some() || self.tests.is_some() {
            return Err(Error::Busy);
        }
        let id = self.id()?;
        let cancel = Flag::default();
        let flag = cancel.clone();
        let worker = Builder::new()
            .name("selector-check".into())
            .spawn(move || {
                if flag.load(Ordering::Acquire) {
                    return Err(Error::Cancelled);
                }
                task.run()
            })
            .map_err(|_| Error::Unavailable)?;
        self.sweep = Some(Sweep {
            id,
            selector,
            members: members.to_vec(),
            complete,
            cancel,
            worker,
        });
        Ok(id)
    }
    pub fn refresh(
        &mut self,
        db: &Store,
        engines: &Engines,
        settings: &Settings,
        tun_active: bool,
        route: bool,
        id: Id,
    ) -> Result<u64> {
        if self.download_count() >= MAX_DOWNLOADS {
            return Err(Error::Busy);
        }
        self.available(route, id)?;
        let (source, hwid) = if route {
            (db.get_route(id)?.remote_url.ok_or(Error::InvalidUrl)?, None)
        } else {
            let g = db.get_group(id)?;
            (g.subscription.ok_or(Error::InvalidUrl)?, g.hwid)
        };
        let job = self.id()?;
        let cancel = Flag::default();
        let flag = cancel.clone();
        let engines = engines.clone();
        let direct_dns = settings.dns.direct.clone();
        let worker = Builder::new()
            .name("refresh".into())
            .spawn(move || {
                let try_fetch = |via: Option<(u16, &MixedAuth)>, compat_ua: bool| {
                    let data =
                        vaelis_net::download_with(&source, hwid.as_ref(), via, compat_ua, &flag)?;
                    if route {
                        Ok(Fetched::Route(Box::new(vaelis_routing::from_share(
                            &data.data.0,
                        )?)))
                    } else {
                        let profiles = vaelis_subscription::parse_remote(&data.data.0)?;
                        Ok(Fetched::Servers(profiles, data.quota))
                    }
                };
                let mut outcome = try_fetch(None, false);
                if !route && matches!(outcome, Err(Error::InvalidSubscription | Error::Network)) {
                    let compat = try_fetch(None, true);
                    if compat.is_ok() {
                        outcome = compat;
                    }
                }
                if tun_active
                    && matches!(
                        outcome,
                        Err(Error::Network | Error::Timeout | Error::InvalidSubscription)
                    )
                    && let Ok((_guard, port, auth)) =
                        vaelis_engine::direct_listener(&engines, &direct_dns, &flag)
                {
                    let mut direct_res = try_fetch(Some((port, &auth)), false);
                    if !route
                        && matches!(direct_res, Err(Error::InvalidSubscription | Error::Network))
                    {
                        let compat = try_fetch(Some((port, &auth)), true);
                        if compat.is_ok() {
                            direct_res = compat;
                        }
                    }
                    if direct_res.is_ok() {
                        outcome = direct_res;
                    }
                }
                outcome
            })
            .map_err(|_| Error::Unavailable)?;
        let key = (route, id);
        self.attempts.insert(key, Instant::now());
        self.downloads.push(Fetch {
            id: job,
            key,
            cancel,
            worker,
        });
        Ok(job)
    }
    pub fn automatic(
        &mut self,
        db: &Store,
        engines: &Engines,
        settings: &Settings,
        active_route: Option<Id>,
        tun_active: bool,
    ) -> Result<()> {
        self.attempts.retain(|_, v| v.elapsed() < RETRY);
        if settings.refresh_minutes == 0 && settings.route_refresh_minutes == 0 {
            return Ok(());
        }
        let mut last_error = None;
        for (route, id) in db.due_sources(
            now(),
            settings.refresh_minutes,
            settings.route_refresh_minutes,
        )? {
            if self.download_count() >= MAX_DOWNLOADS {
                break;
            }
            if (route && active_route == Some(id))
                || self.attempts.contains_key(&(route, id))
                || self.available(route, id).is_err()
            {
                continue;
            }
            if let Err(e) = self.refresh(db, engines, settings, tun_active, route, id) {
                self.attempts.insert((route, id), Instant::now());
                last_error = Some(e);
            }
        }
        last_error.map_or(Ok(()), Err)
    }

    pub fn speed(
        &mut self,
        db: &Store,
        engines: &Engines,
        profile: Id,
        include_direct: bool,
        url: Option<Secret>,
        settings: &Settings,
    ) -> Result<u64> {
        if self.speed.is_some() || self.tests.is_some() || self.sweep.is_some() {
            return Err(Error::Busy);
        }
        if profile < 0 {
            return Err(Error::InvalidInput);
        }
        let mut vpn = Some(prepare_probe(
            db,
            profile,
            TestKind::Download,
            url.as_ref(),
            settings,
        )?);
        let id = self.id()?;
        let engines = engines.clone();
        let direct = settings.dns.direct.clone();
        let cancel = Flag::default();
        let flag = cancel.clone();
        let (tx, samples) = std::sync::mpsc::channel();
        let worker = Builder::new()
            .name("speed".into())
            .spawn(move || {
                compare(
                    include_direct,
                    &flag,
                    |phase| {
                        let plan = if phase == SpeedPhase::Vpn {
                            vpn.take()
                        } else {
                            None
                        };
                        vaelis_engine::ProbePlan::speed(
                            plan,
                            &engines,
                            &direct,
                            url.as_ref(),
                            &flag,
                        )
                    },
                    |sample| {
                        let _ = tx.send(sample);
                    },
                )
            })
            .map_err(|_| Error::Unavailable)?;
        self.speed = Some(SpeedJob {
            id,
            profile,
            cancel,
            samples,
            worker,
        });
        Ok(id)
    }

    pub fn test(
        &mut self,
        ids: Vec<Id>,
        kind: TestKind,
        url: Option<Secret>,
        settings: &Settings,
    ) -> Result<u64> {
        if self.speed.is_some() || self.tests.is_some() || self.sweep.is_some() {
            return Err(Error::Busy);
        }
        if ids.is_empty() || ids.len() > MAX_PROFILES {
            return Err(Error::LimitExceeded);
        }
        let mut seen = HashSet::with_capacity(ids.len());
        if ids.iter().any(|&id| id < 0 || !seen.insert(id)) {
            return Err(Error::InvalidInput);
        }
        match (&url, kind) {
            (None, TestKind::Tcp | TestKind::Url | TestKind::Download | TestKind::Upload) => (),
            (Some(_), TestKind::Tcp) => return Err(Error::InvalidInput),
            (Some(u), _) => {
                remote_url(&u.0)?;
            }
            _ => return Err(Error::InvalidUrl),
        }
        let job = self.id()?;
        self.tests = Some(Batch {
            route: None,
            id: job,
            cancel: Flag::default(),
            queue: ids.into(),
            running: Vec::new(),
            kind,
            url,
            settings: settings.clone(),
            tested_url_profiles: Vec::new(),
            error: None,
        });
        Ok(job)
    }

    pub fn poll(
        &mut self,
        db: &Store,
        engines: &Engines,
        active: &HashSet<Id>,
        active_route: Option<Id>,
        tun_active: bool,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        if let Some(job) = &self.speed {
            let done = job.worker.is_finished();
            events.extend(job.samples.try_iter().map(|sample| Event::Speed {
                job_id: job.id,
                sample,
            }));
            if done && let Some(job) = self.speed.take() {
                let result = job.worker.join().unwrap_or(Err(Error::Internal));
                let error = if job.cancel.load(Ordering::Acquire) {
                    Some(Error::Cancelled)
                } else {
                    result.err()
                };
                events.push(Event::Finished {
                    job_id: job.id,
                    error,
                    changes: None,
                });
            }
        }
        if self
            .install
            .as_ref()
            .is_some_and(|i| i.worker.is_finished())
            && let Some(job) = self.install.take()
        {
            let staged = job.worker.join().unwrap_or(Err(Error::Internal));
            let error = if job.cancel.load(Ordering::Acquire) {
                Some(Error::Cancelled)
            } else {
                staged.and_then(|file| file.publish()).err()
            };
            if error.is_none() {
                events.push(Event::Catalog);
            }
            events.push(log(Log::RuleSet, error));
            events.push(Event::Finished {
                job_id: job.id,
                error,
                changes: None,
            });
        }
        if self.sweep.as_ref().is_some_and(|s| s.worker.is_finished())
            && let Some(s) = self.sweep.take()
        {
            let result = s.worker.join().unwrap_or(Err(Error::Internal));
            let result = if s.cancel.load(Ordering::Acquire) {
                Err(Error::Cancelled)
            } else {
                result.and_then(|delays| {
                    db.record_recheck(s.selector, &s.members, &delays, s.complete)
                })
            };
            let error = match result {
                Ok(results) => {
                    events.extend(results.into_iter().map(|result| Event::Test {
                        job_id: s.id,
                        result,
                    }));
                    events.push(Event::Catalog);
                    None
                }
                Err(e) => Some(e),
            };
            events.push(Event::Finished {
                job_id: s.id,
                error,
                changes: None,
            });
        }
        // Construct the large protection set only when a catalogue mutation is due.
        let mut guard = None;
        for i in (0..self.downloads.len()).rev() {
            if !self.downloads[i].worker.is_finished() {
                continue;
            }
            let Fetch {
                id,
                key: (_, target),
                cancel,
                worker,
            } = self.downloads.swap_remove(i);
            let result = worker
                .join()
                .unwrap_or(Err(Error::Internal))
                .and_then(|fetched| {
                    if cancel.load(Ordering::Acquire) {
                        return Err(Error::Cancelled);
                    }
                    match fetched {
                        Fetched::Servers(items, quota) => {
                            let protected = guard.get_or_insert_with(|| {
                                let mut ids = active.clone();
                                self.protect_tests(&mut ids);
                                ids
                            });
                            db.import(target, items, true, protected, Some(&quota))
                                .map(Some)
                        }
                        Fetched::Route(r) => {
                            if active_route == Some(target) {
                                return Err(Error::Busy);
                            }
                            db.update_remote_route(target, *r)?;
                            Ok(None)
                        }
                    }
                });
            let (changes, error) = match result {
                Ok(changes) => {
                    events.push(Event::Catalog);
                    (changes, None)
                }
                Err(e) => (None, Some(e)),
            };
            events.push(log(Log::Refresh, error));
            events.push(Event::Finished {
                job_id: id,
                error,
                changes,
            });
        }
        if let Some(batch) = self.tests.as_mut()
            && batch.poll(db, engines, &mut events, tun_active)
        {
            // Keep the legacy group flag for compatibility. Diagnostics never
            // prune profiles; cleanup requires a separate, confirmed workflow.
            let error = if batch.cancel.load(Ordering::Acquire) {
                Some(Error::Cancelled)
            } else {
                batch.error
            };
            events.push(log(Log::Probe, error));
            events.push(Event::Catalog);
            events.push(Event::Finished {
                job_id: batch.id,
                error,
                changes: None,
            });
            self.tests = None;
        }
        if self
            .update_check
            .as_ref()
            .is_some_and(|u| u.worker.is_finished())
            && let Some(job) = self.update_check.take()
        {
            let result = if job.cancel.load(Ordering::Acquire) {
                Err(Error::Cancelled)
            } else {
                job.worker.join().unwrap_or(Err(Error::Internal))
            };
            let error = match result {
                Ok(info) => {
                    events.push(Event::Update {
                        job_id: job.id,
                        info,
                    });
                    None
                }
                Err(e) => Some(e),
            };
            events.push(log(Log::Update, error));
            events.push(Event::Finished {
                job_id: job.id,
                error,
                changes: None,
            });
        }
        if self
            .update_download
            .as_ref()
            .is_some_and(|u| u.worker.is_finished())
            && let Some(job) = self.update_download.take()
        {
            let result = if job.cancel.load(Ordering::Acquire) {
                Err(Error::Cancelled)
            } else {
                job.worker.join().unwrap_or(Err(Error::Internal))
            };
            let error = match result {
                Ok(package) => {
                    events.push(Event::UpdateReady {
                        job_id: job.id,
                        package,
                    });
                    None
                }
                Err(e) => Some(e),
            };
            events.push(log(Log::Update, error));
            events.push(Event::Finished {
                job_id: job.id,
                error,
                changes: None,
            });
        }
        events
    }

    pub fn shutdown(&mut self) {
        if let Some(job) = self.install.take() {
            job.cancel.store(true, Ordering::Release);
        }
        if let Some(job) = self.update_check.take() {
            job.cancel.store(true, Ordering::Release);
        }
        if let Some(job) = self.update_download.take() {
            job.cancel.store(true, Ordering::Release);
        }
        if let Some(job) = self.speed.take() {
            job.cancel.store(true, Ordering::Release);
            let _ = job.worker.join();
        }
        self.stop_recheck();
        if let Some(sweep) = self.sweep.take() {
            let _ = sweep.worker.join();
        }
        for f in &self.downloads {
            f.cancel.store(true, Ordering::Release);
        }
        if let Some(batch) = self.tests.take() {
            batch.cancel.store(true, Ordering::Release);
            // A probe can own child processes. Allow it to terminate and reap
            // them before exiting, even if the UI has gone away.
            for (_, worker) in batch.running {
                let _ = worker.join();
            }
        }
        self.downloads.clear();
    }
}
impl Drop for Jobs {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl Batch {
    fn result(&mut self, db: &Store, result: TestResult, events: &mut Vec<Event>) {
        if let Err(e) = db.save_probe(self.kind, &result) {
            self.error = Some(e);
        } else if self.kind == TestKind::Url
            && matches!(result.error, None | Some(Error::Network | Error::Timeout))
        {
            self.tested_url_profiles.push(result.profile_id);
        }
        events.push(Event::Test {
            job_id: self.id,
            result,
        });
    }

    fn poll(
        &mut self,
        db: &Store,
        engines: &Engines,
        events: &mut Vec<Event>,
        tun_active: bool,
    ) -> bool {
        if self.cancel.load(Ordering::Acquire) {
            self.queue.clear();
        }
        for idx in (0..self.running.len()).rev() {
            if !self.running[idx].1.is_finished() {
                continue;
            }
            let (id, worker) = self.running.swap_remove(idx);
            let result = worker.join().unwrap_or(TestResult {
                profile_id: id,
                error: Some(Error::Internal),
                ..Default::default()
            });
            self.result(db, result, events);
        }
        let limit = usize::from(self.settings.test_concurrency).min(match self.kind {
            TestKind::Tcp => 16,
            TestKind::Url => 8,
            _ => 4,
        });
        // Refresh once per dispatch wave, including after a network handoff.
        let selected = if tun_active && self.running.len() < limit && !self.queue.is_empty() {
            vaelis_sys::ProbeInterface::current()
                .map(|iface| vaelis_engine::ProbeRoute::refresh(&mut self.route, iface))
        } else {
            if !tun_active {
                self.route = None;
            }
            Ok(())
        };
        // Also cap immediate errors per iteration so a bad list cannot starve IPC.
        for _ in self.running.len()..limit {
            let Some(id) = self.queue.pop_front() else {
                break;
            };
            let flag = self.cancel.clone();
            let engine = engines.clone();
            let run = selected
                .and_then(|()| {
                    prepare_probe(db, id, self.kind, self.url.as_ref(), &self.settings)
                        .map(|p| p.on_route(self.route.as_ref()))
                })
                .and_then(|plan| {
                    Builder::new()
                        .name("probe".into())
                        .spawn(move || plan.run(&engine, &flag))
                        .map_err(|_| Error::Unavailable)
                });
            match run {
                Ok(worker) => self.running.push((id, worker)),
                Err(e) => self.result(
                    db,
                    TestResult {
                        profile_id: id,
                        error: Some(e),
                        ..Default::default()
                    },
                    events,
                ),
            }
        }
        self.queue.is_empty() && self.running.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_refresh_preserves_catalog_and_prepares_only_proxy_probes() {
        use vaelis_config::Catalog;
        let db = Store::memory().unwrap();
        let gid = db
            .save_group(
                None,
                &Group {
                    name: "Synthetic".into(),
                    subscription: Some(Secret("https://sub.example.org/".into())),
                    ..Default::default()
                },
            )
            .unwrap();
        let mut docs:Vec<_>=(0..33).map(|i|serde_json::json!({"remarks":format!("Choice {i}"),
            "outbounds":[{"protocol":"socks","tag":"HUB:relay","settings":{"servers":[{"address":"edge.example.org","port":443}]}}]
        })).collect();
        let refresh = |docs: &[serde_json::Value]| {
            let raw = encode64(&serde_json::to_vec(docs).unwrap());
            let profiles = vaelis_subscription::parse_remote(&raw)?;
            db.import(
                gid,
                profiles,
                true,
                &HashSet::new(),
                Some(&Quota::default()),
            )
        };
        assert_eq!(refresh(&docs).unwrap().added.len(), 33);
        let rows = db.members(gid).unwrap();
        assert_eq!(rows.len(), 33);
        for (i, p) in rows.iter().enumerate() {
            assert_eq!(p.name, format!("Choice {i}"));
            assert_eq!(p.kind, Protocol::XrayConfig);
        }
        let settings = Settings::default();
        assert!(matches!(
            prepare_probe(&db, rows[0].id, TestKind::Tcp, None, &settings),
            Err(Error::Unsupported)
        ));
        assert!(prepare_probe(&db, rows[0].id, TestKind::Url, None, &settings).is_ok());
        docs[0]["api"] = serde_json::json!({"tag":"control"});
        assert_eq!(refresh(&docs), Err(Error::InvalidSubscription));
        assert_eq!(db.members(gid).unwrap(), rows);
    }

    #[test]
    fn speed_order_and_cancel() {
        for direct in [true, false] {
            let mut phases = vec![];
            compare(
                direct,
                &AtomicBool::new(false),
                |phase| SpeedSample {
                    phase,
                    error: Some(Error::Network),
                    ..Default::default()
                },
                |sample| phases.push(sample.phase),
            )
            .unwrap();
            assert_eq!(
                phases,
                if direct {
                    vec![SpeedPhase::Direct, SpeedPhase::Vpn]
                } else {
                    vec![SpeedPhase::Vpn]
                }
            );
        }
        let cancel = AtomicBool::new(false);
        assert_eq!(
            compare(
                true,
                &cancel,
                |phase| {
                    assert_eq!(phase, SpeedPhase::Direct);
                    SpeedSample::default()
                },
                |_| cancel.store(true, Ordering::Release)
            ),
            Err(Error::Cancelled)
        );
        for kind in [TestKind::Download, TestKind::Upload] {
            assert!(
                Jobs::default()
                    .test(vec![1], kind, None, &Settings::default())
                    .is_ok()
            );
        }
        assert_eq!(
            Jobs::default().test(vec![1], TestKind::ExitIp, None, &Settings::default()),
            Err(Error::InvalidUrl)
        );
    }

    #[test]
    fn url_tests_keep_profiles_with_legacy_cleanup_enabled() {
        let db = Store::memory().unwrap();
        let gid = db
            .save_group(
                None,
                &Group {
                    name: "URL tests".into(),
                    auto_clear_unavailable: true,
                    ..Group::default()
                },
            )
            .unwrap();
        let ids = ["ok.example", "network.example", "timeout.example"].map(|host| {
            let profile = vaelis_config::from_value(serde_json::json!({
                "type": "socks", "tag": host, "server": host, "server_port": 1080
            }))
            .unwrap();
            db.save_profile(None, gid, profile).unwrap()
        });
        let root = tempfile::tempdir().unwrap();
        let engines = Engines::new(root.path()).unwrap();
        let mut jobs = Jobs::default();
        for cancelled in [false, true, false] {
            let job_id = jobs
                .test(ids.to_vec(), TestKind::Url, None, &Settings::default())
                .unwrap();
            let batch = jobs.tests.as_mut().unwrap();
            // Feed deterministic probe results through the normal result handler.
            let mut probe_events = Vec::new();
            for error in [None, Some(Error::Network), Some(Error::Timeout)] {
                let profile_id = batch.queue.pop_front().unwrap();
                batch.result(
                    &db,
                    TestResult {
                        profile_id,
                        error,
                        latency_ms: error.is_none().then_some(45),
                        ..TestResult::default()
                    },
                    &mut probe_events,
                );
            }
            if cancelled {
                jobs.cancel(job_id).unwrap();
            }
            let events = jobs.poll(&db, &engines, &HashSet::new(), None, false);
            assert!(events.iter().any(|event| matches!(
                event,
                Event::Finished { job_id: id, error, changes: None }
                    if *id == job_id && *error == cancelled.then_some(Error::Cancelled)
            )));
            let profiles = db.profiles(gid, 0, 10).unwrap();
            assert_eq!(profiles.iter().map(|p| p.id).collect::<Vec<_>>(), ids);
            assert_eq!(profiles[0].latency_ms, Some(45));
        }
        assert!(db.get_group(gid).unwrap().auto_clear_unavailable);
    }
}
