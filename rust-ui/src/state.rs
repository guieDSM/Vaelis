//! Runtime and catalog reducer. Every request has a purpose, but no pending
//! request retains a copy of a password, subscription or imported document.
use crate::{
    core_client::{Command, CoreClient, Event, Frame, Reply, Request, Topic, VERSION, dto::*},
    model::{Profile, Rate},
    validation::{Checked, Issue},
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

const PAGE: u16 = 128;
// Match the v1 SDK window. Queued requests keep their correlation IDs.
const MAX_PENDING: usize = 4;
// Safe aggregate ceiling across all groups (MAX_PROFILES is enforced per group).
const MAX_TOTAL_PROFILES: usize = 100_000;
const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Loading,
    Idle,
    Connecting,
    Online,
    Disconnecting,
    Recovering,
    Offline,
    Closing,
}

#[derive(Default)]
pub struct Link {
    pub phase: Phase,
    pub runtime: Runtime,
    pub desired: Start,
    pub selected: Option<Id>,
    next: Option<Start>,
}

impl Link {
    pub fn ready(&self) -> bool {
        matches!(self.phase, Phase::Online | Phase::Idle)
    }
    pub fn running(&self) -> bool {
        self.runtime.profile_id.is_some() && self.phase != Phase::Offline
    }
    pub fn current(&self) -> Option<Id> {
        self.runtime.profile_id.or(self.selected)
    }
    pub fn apply(&mut self, state: Runtime) {
        // An online status refresh must not overwrite a separately selected next start.
        if let Some(id) = state.profile_id
            && !(self.runtime.profile_id == Some(id)
                && self.selected.is_some_and(|selected| selected != id))
        {
            self.selected = Some(id);
            self.desired = Start {
                profile_id: id,
                route_id: state.route_id,
                system_proxy: state.system_proxy,
                tun: state.tun,
                system_dns: state.system_dns,
            };
        }
        self.runtime = state;
        self.phase = if self.runtime.profile_id.is_some() {
            Phase::Online
        } else {
            Phase::Idle
        };
    }

    pub fn lost(&mut self) {
        self.phase = Phase::Offline;
        self.runtime = Runtime::default();
        self.next = None;
    }

    fn begin(&mut self, candidate: Start) -> Checked<(Command, Purpose)> {
        if !self.ready() {
            return Err(Issue::Busy);
        }
        if self.runtime.recovery_pending {
            return Err(Issue::Recovery);
        }
        self.next = Some(candidate.clone());
        if self.running() {
            self.phase = Phase::Disconnecting;
            Ok((Command::Stop {}, Purpose::Stop))
        } else {
            self.phase = Phase::Connecting;
            Ok((Command::Validate { start: candidate }, Purpose::Validate))
        }
    }

    fn stopped(&mut self, state: Runtime) -> Checked<Option<(Command, Purpose)>> {
        self.apply(state);
        if let Some(plan) = self.next.take() {
            if self.runtime.recovery_pending {
                return Err(Issue::Recovery);
            }
            if self.running() {
                return Err(Issue::Active);
            }
            self.begin(plan).map(Some)
        } else {
            Ok(None)
        }
    }
}

/// UI-owned replies carry a request token so dismissing an editor never opens
/// an older editor or applies an old preview to the new input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Hello,
    Subscribe,
    Status,
    Validate,
    Start,
    Stop,
    Pause,
    Recover,
    Shutdown,
    Groups(u64),
    Profiles(u64, Id, u32),
    Routes(u64),
    Settings,
    Stats,
    Connections(u32),
    History,
    Selection,
    Test,
    SpeedCompare,
    Refresh,
    Cancel,
    EditProfile(Id, bool),
    EditGroup(Id),
    ArchiveGroup(Id),
    Preview,
    PreviewRoute,
    PreviewSource(bool),
    LoadRoute(Id),
    Coverage(Id),
    Explain,
    ExportProfile,
    ExportRoute(bool),
    SaveProfile,
    SaveGroup,
    SaveSubscription,
    Prune,
    SaveRoute,
    AddSource,
    Mutate,
    SaveSettings,
    Capture,
    OtpList,
    OtpCode(Id),
    OtpMutation,
    Keys,
    Migration,
    Archive,
    RuleSets,
    AssetChoices,
    BindRoute(Id),
    Backups,
    Backup,
    Restore,
    CheckUpdate(bool),
    DownloadUpdate,
}

pub enum Effect {
    Reply(u64, Purpose, Reply),
    Failed(u64, Purpose, Issue),
    Event(Event),
    Changed,
    End,
}

#[derive(Default)]
struct Loading {
    generation: u64,
    profiles: Vec<Profile>,
    active_group: Option<Id>,
    group_count: usize,
    groups: VecDeque<Id>,
    waiting: bool,
}

pub const FRESH_SECONDS: i64 = 300;
pub struct Series {
    pub total: usize,
    pub job: u64,
    pub kind: TestKind,
    pub targets: BTreeSet<Id>,
    pub finished: bool,
    pub cancelled: bool,
    pub started: i64,
}
#[derive(Clone, Default)]
pub struct SpeedState {
    pub job: Option<u64>,
    pub profile_id: Option<Id>,
    pub include_direct: bool,
    pub running: bool,
    pub direct: Option<SpeedSample>,
    pub vpn: Option<SpeedSample>,
    pub error: Option<Issue>,
}
#[derive(Default)]
pub struct Store {
    pub handshake_complete: bool,
    pub already_running: bool,
    pub link: Link,
    pub capabilities: Capabilities,
    pub settings: Settings,
    pub groups: Vec<GroupInfo>,
    pub profiles: Arc<Vec<Profile>>,
    positions: HashMap<Id, usize>,
    pub recent_profile_ids: Vec<Id>,
    pub series: Option<Series>,
    pub speed: SpeedState,
    pending_test: Option<(u64, TestKind, BTreeSet<Id>)>,
    pending_speed: Option<(u64, Id, bool)>,
    test_tail: VecDeque<Command>,
    continuing: Option<u64>,
    pub favorites: BTreeSet<Id>,
    pub routes: Vec<RouteInfo>,
    pub stats: Stats,
    pub rates: VecDeque<Rate>,
    pub connections: Vec<Connection>,
    pub connection_version: u64,
    pub jobs: BTreeSet<u64>,
    pub test_results: BTreeMap<Id, TestResult>,
    pub issue: Option<Issue>,
    pub last_code: Option<Error>,
    pub effects: VecDeque<Effect>,
    pub catalog_version: u64,
    pub ready_settings: bool,
    pub last_confirmed_modes: Option<(bool, bool, bool)>,
    last_stats_progress: Option<Instant>,
    silent_jobs: BTreeSet<u64>,
    pending: BTreeMap<u64, (Purpose, Instant)>,
    queue: VecDeque<(Request, Purpose)>,
    id: u64,
    sequence: u64,
    loading: Loading,
    staged_connections: Vec<Connection>,
    dirty: bool,
    exited: bool,
    shutdown_ack: Option<Instant>,
    paused_edit: Option<(Command, Purpose, Start)>,
    resume: Option<(u64, u64, Start)>,
}

impl Store {
    pub fn best_now(&self, group: Id, at: i64) -> Option<(Id, u32)> {
        let s = self.series.as_ref()?;
        if self.pending_test.is_some()
            || !s.finished
            || s.cancelled
            || !matches!(s.kind, TestKind::Tcp | TestKind::Url)
            || !(0..=FRESH_SECONDS).contains(&at.saturating_sub(s.started))
            || !self
                .group(group)
                .is_some_and(|g| g.subscribed && !g.archived)
        {
            return None;
        }
        self.test_results
            .values()
            .filter(|r| {
                r.error.is_none()
                    && s.targets.contains(&r.profile_id)
                    && self
                        .profile(r.profile_id)
                        .is_some_and(|p| p.group == group && p.protocol != "autoselector")
            })
            .filter_map(|r| Some((r.profile_id, r.latency_ms?)))
            .min_by_key(|&(id, ms)| (ms, id))
    }
    pub fn toggle_favorite(&mut self, id: Id) -> Checked<bool> {
        if self.favorites.remove(&id) {
            return Ok(false);
        }
        if self.favorites.len() >= crate::preferences::MAX_FAVORITES {
            return Err(Issue::TooLarge);
        }
        Ok(self.favorites.insert(id))
    }
    pub fn start(&mut self) {
        self.queue(Command::Hello {}, Purpose::Hello);
    }

    pub fn queue(&mut self, mut command: Command, purpose: Purpose) -> u64 {
        self.id += 1;
        if let Command::SpeedCompare {
            profile_id,
            include_direct,
            ..
        } = &command
        {
            self.pending_speed = Some((self.id, *profile_id, *include_direct));
            self.speed = SpeedState {
                profile_id: Some(*profile_id),
                include_direct: *include_direct,
                running: true,
                ..Default::default()
            };
        }
        if let Command::Test { kind, ids, url } = &mut command {
            self.test_tail.clear();
            self.continuing = None;
            if ids.len() > MAX_PROFILES {
                for chunk in ids[MAX_PROFILES..].chunks(MAX_PROFILES) {
                    self.test_tail.push_back(Command::Test {
                        kind: *kind,
                        ids: chunk.to_vec(),
                        url: url.clone(),
                    });
                }
                ids.truncate(MAX_PROFILES);
            }
            self.pending_test = Some((self.id, *kind, ids.iter().copied().collect()));
        }
        if let Command::Cancel { job_id } = &command
            && let Some(s) = self.series.as_mut().filter(|s| s.job == *job_id)
        {
            s.cancelled = true;
        }
        self.queue
            .push_back((Request::new(self.id, command), purpose));
        self.id
    }

    pub fn pending(&self, purpose: Purpose) -> bool {
        self.pending.values().any(|(p, _)| *p == purpose)
            || self.queue.iter().any(|(_, p)| *p == purpose)
    }

    pub fn loading(&self) -> bool {
        self.loading.waiting
    }

    pub fn has_outgoing(&self) -> bool {
        if self.link.phase == Phase::Offline || self.exited {
            return false;
        }
        (!self.queue.is_empty() && self.can_submit()) || self.can_refresh_catalog()
    }

    fn can_refresh_catalog(&self) -> bool {
        // Publish latency changes together, including multi-request series.
        self.dirty
            && !self.loading.waiting
            && self.link.ready()
            && self.pending_test.is_none()
            && self.series.as_ref().is_none_or(|s| s.finished)
    }
    fn can_submit(&self) -> bool {
        // Until ownership is confirmed, only Hello may reach the pipe. A
        // subsequent send to a closed writer could mask the child's exit code.
        self.pending.len() < MAX_PENDING
            && !self.pending.values().any(|(p, _)| *p == Purpose::Hello)
            && (self.link.phase != Phase::Closing || self.pending.is_empty())
    }

    pub fn profile(&self, id: Id) -> Option<&Profile> {
        self.positions.get(&id).and_then(|&i| self.profiles.get(i))
    }
    pub fn group(&self, id: Id) -> Option<&GroupInfo> {
        self.groups.iter().find(|g| g.id == id)
    }
    pub fn route(&self, id: Id) -> Option<&RouteInfo> {
        self.routes.iter().find(|r| r.id == id)
    }
    pub fn is_archived(&self, profile: &Profile) -> bool {
        self.group(profile.group)
            .is_some_and(|group| group.archived)
    }

    pub fn current(&self) -> Option<&Profile> {
        self.link.current().and_then(|id| self.profile(id))
    }

    pub fn connect(&mut self, mut plan: Start) -> Checked<()> {
        if !self.ready_settings {
            return Err(Issue::Busy);
        }
        crate::validation::listener(&self.settings, &plan)?;
        if self.profile(plan.profile_id).is_none() {
            return Err(Issue::Missing);
        }
        if plan.route_id.is_some_and(|id| self.route(id).is_none()) {
            return Err(Issue::Missing);
        }
        if plan.system_proxy && !self.capabilities.system_proxy
            || plan.system_dns && !self.capabilities.system_dns
        {
            return Err(Issue::Unsupported);
        }
        if plan.tun && !self.capabilities.privileged {
            return Err(Issue::Permission);
        }
        if plan.system_dns {
            crate::validation::system_dns(&self.settings.dns)?;
        }
        if !self.link.running() {
            self.link.selected = Some(plan.profile_id);
        }
        if plan.route_id.is_none() {
            plan.route_id = self.link.desired.route_id;
        }
        let (cmd, p) = self.link.begin(plan)?;
        self.queue(cmd, p);
        Ok(())
    }

    pub fn stop(&mut self) -> Checked<()> {
        if self.link.phase != Phase::Online {
            return Err(Issue::Busy);
        }
        self.link.next = None;
        self.link.phase = Phase::Disconnecting;
        self.queue(Command::Stop {}, Purpose::Stop);
        Ok(())
    }

    pub fn requires_pause(&self, op: &Command) -> bool {
        if !self.link.running() {
            return false;
        }
        let active = self.link.runtime.route_id;
        match op {
            Command::SetSettings { .. } => true,
            Command::SaveRoute { id: Some(id), .. } => Some(*id) == active,
            Command::Exceptions { route_ids, .. } => {
                active.is_some_and(|id| route_ids.contains(&id))
            }
            _ => false,
        }
    }

    /// Consent applies to one edit and one restore attempt. A failed stop
    /// never writes, and a lost session never replays the deferred command.
    pub fn pause_for_edit(&mut self, op: Command, purpose: Purpose) -> Checked<u64> {
        if self.link.phase != Phase::Online
            || !self.requires_pause(&op)
            || self.paused_edit.is_some()
            || self.resume.is_some()
        {
            return Err(Issue::Busy);
        }
        self.paused_edit = Some((op, purpose, self.link.desired.clone()));
        self.link.phase = Phase::Disconnecting;
        Ok(self.queue(Command::Stop {}, Purpose::Pause))
    }

    fn finish_edit(&mut self, id: u64) -> (u64, Option<Start>) {
        if self.resume.as_ref().is_some_and(|(edit, _, _)| *edit == id)
            && let Some((_, token, plan)) = self.resume.take()
        {
            return (token, Some(plan));
        }
        (id, None)
    }

    fn restore_connection(&mut self, plan: Option<Start>) {
        if let Some(plan) = plan
            && self.link.phase == Phase::Idle
        {
            match self.link.begin(plan) {
                Ok((op, p)) => {
                    self.queue(op, p);
                }
                Err(issue) => self.issue = Some(issue),
            }
        }
    }

    pub fn recover(&mut self) {
        if self.link.ready() && self.link.runtime.recovery_pending {
            self.link.phase = Phase::Recovering;
            self.queue(Command::Recover {}, Purpose::Recover);
        }
    }

    pub fn refresh(&mut self) {
        if !self.link.ready() {
            return;
        }
        if self.loading.waiting {
            self.dirty = true;
            return;
        }
        self.dirty = false;
        let gen_id = self.loading.generation + 1;
        self.loading = Loading {
            generation: gen_id,
            waiting: true,
            ..Loading::default()
        };
        self.queue(Command::Groups {}, Purpose::Groups(gen_id));
        self.queue(Command::Routes {}, Purpose::Routes(gen_id));
    }

    pub fn observe(&mut self, show_traffic: bool, show_connections: bool) {
        if self.link.phase != Phase::Online {
            return;
        }
        if show_traffic && self.settings.stats && !self.pending(Purpose::Stats) {
            self.queue(Command::Stats {}, Purpose::Stats);
        }
        if show_connections
            && self
                .pending
                .values()
                .all(|(p, _)| !matches!(p, Purpose::Connections(_)))
            && !self
                .queue
                .iter()
                .any(|(_, p)| matches!(p, Purpose::Connections(_)))
        {
            self.staged_connections.clear();
            self.queue(
                Command::Connections {
                    offset: 0,
                    limit: PAGE,
                },
                Purpose::Connections(0),
            );
        }
    }

    pub fn shutdown(&mut self) {
        self.paused_edit = None;
        self.resume = None;
        if self.link.phase == Phase::Offline {
            self.effects.push_back(Effect::End);
            return;
        }
        if self.link.phase != Phase::Closing {
            // Closing immediately after launch must still respect the v1 handshake.
            self.queue.retain(|(_, purpose)| *purpose == Purpose::Hello);
            self.link.phase = Phase::Closing;
            self.link.next = None;
            self.queue(Command::Shutdown {}, Purpose::Shutdown);
        }
    }

    pub fn offline(&mut self, issue: Issue) {
        if issue == Issue::AlreadyRunning {
            self.already_running = true;
            self.effects.clear();
            self.handshake_complete = false;
        }
        self.shutdown_ack = None;
        self.paused_edit = None;
        self.resume = None;
        self.link.lost();
        self.pending.clear();
        self.queue.clear();
        self.jobs.clear();
        self.series = None;
        self.pending_speed = None;
        if self.speed.running {
            self.speed.job = None;
            self.speed.running = false;
            self.speed.error = Some(issue);
        }
        self.pending_test = None;
        self.test_tail.clear();
        self.continuing = None;
        self.loading.waiting = false;
        self.connections.clear();
        self.connection_version += 1;
        self.stats = Stats::default();
        self.issue = Some(issue);
    }

    pub fn deadline(&self) -> Option<Duration> {
        self.pending
            .values()
            .map(|(_, sent)| TIMEOUT.saturating_sub(sent.elapsed()))
            .chain(
                self.shutdown_ack
                    .map(|t| TIMEOUT.saturating_sub(t.elapsed())),
            )
            .min()
    }

    /// Drain a bounded slice per frame. A busy source cannot starve input.
    pub fn pump(&mut self, client: &mut impl CoreClient) -> bool {
        if self.link.phase == Phase::Offline || self.exited {
            return false;
        }
        let mut drained = 0;
        while drained < 64 {
            match client.poll() {
                Ok(None) => break,
                Ok(Some(frame)) => {
                    if let Err(issue) = self.accept(frame) {
                        self.offline(issue);
                        return false;
                    }
                    drained += 1;
                }
                Err(issue) => {
                    if self.link.phase == Phase::Closing
                        && self.shutdown_ack.is_some()
                        && issue == Issue::Offline
                    {
                        self.exited = true;
                        self.shutdown_ack = None;
                        self.effects.push_back(Effect::End);
                    } else {
                        self.offline(issue);
                    }
                    return false;
                }
            }
        }
        if self.deadline() == Some(Duration::ZERO) {
            self.offline(Issue::Timeout);
            return false;
        }
        if self.can_refresh_catalog() {
            self.refresh();
        }
        while self.can_submit() {
            let Some((req, p)) = self.queue.pop_front() else {
                break;
            };
            let id = req.id;
            if let Err(e) = client.submit(req) {
                self.offline(e);
                return false;
            }
            self.pending.insert(id, (p, Instant::now()));
        }
        drained == 64
    }

    fn accept(&mut self, frame: Frame) -> Checked<()> {
        match frame {
            Frame::Event { sequence, event } => {
                if self.link.phase == Phase::Closing {
                    return Ok(());
                }
                if sequence <= self.sequence {
                    return Ok(());
                }
                if self.sequence.checked_add(1) != Some(sequence) {
                    self.dirty = true;
                    if !self.pending(Purpose::Status) {
                        self.queue(Command::Status {}, Purpose::Status);
                    }
                    if !self.pending(Purpose::Settings) {
                        self.queue(Command::Settings {}, Purpose::Settings);
                    }
                }
                self.sequence = sequence;
                match &event {
                    Event::State(state) if self.link.ready() => self.apply(state.clone()),
                    Event::Stats(stats) if self.link.phase == Phase::Online => {
                        self.sample(stats.clone())
                    }
                    Event::Catalog => self.dirty = true,
                    Event::Finished { job_id, error, .. } => {
                        let silent = self.silent_jobs.remove(job_id);
                        let known = self.jobs.remove(job_id);
                        if self.speed.job == Some(*job_id) {
                            self.speed.job = None;
                            self.speed.running = false;
                            if let Some(error) = error {
                                self.speed.error = Some(Issue::from_operation(*error));
                            }
                            // Only the comparison card reports this job, even if it was closed.
                            return Ok(());
                        }
                        if let Some(s) = self
                            .series
                            .as_mut()
                            .filter(|s| s.job == *job_id && !s.finished)
                        {
                            s.cancelled |= error.is_some();
                            if s.cancelled || self.link.phase == Phase::Closing {
                                self.test_tail.clear();
                            }
                            if let Some(Command::Test { kind, ids, url }) =
                                self.test_tail.pop_front()
                            {
                                // Only dispatch the next chunk after the prior job has finished.
                                s.finished = true;
                                self.id += 1;
                                self.continuing = Some(self.id);
                                self.pending_test =
                                    Some((self.id, kind, ids.iter().copied().collect()));
                                self.queue.push_back((
                                    Request::new(self.id, Command::Test { kind, ids, url }),
                                    Purpose::Test,
                                ));
                            } else {
                                s.finished = true;
                            }
                        }
                        if !silent {
                            self.dirty = true;
                            if known && let Some(error) = error {
                                self.last_code = Some(*error);
                                self.issue = Some(Issue::from_operation(*error));
                            }
                        }
                    }
                    Event::Speed { job_id, sample } if self.speed.job == Some(*job_id) => {
                        match sample.phase {
                            SpeedPhase::Direct => self.speed.direct = Some(sample.clone()),
                            SpeedPhase::Vpn => self.speed.vpn = Some(sample.clone()),
                        }
                    }
                    Event::Test { result, job_id }
                        if self.series.as_ref().is_some_and(|s| {
                            s.job == *job_id
                                && !s.finished
                                && !s.cancelled
                                && s.targets.contains(&result.profile_id)
                        }) && self.test_results.len() < MAX_TOTAL_PROFILES =>
                    {
                        self.test_results
                            .entry(result.profile_id)
                            .or_insert_with(|| result.clone());
                    }
                    _ => {}
                }
                if matches!(
                    event,
                    Event::Capture(_)
                        | Event::Log { .. }
                        | Event::Finished { .. }
                        | Event::Update { .. }
                        | Event::UpdateReady { .. }
                ) {
                    self.effects.push_back(Effect::Event(event));
                }
            }
            Frame::Response { id, result } => {
                let (purpose, _) = self.pending.remove(&id).ok_or(Issue::Protocol)?;
                if self.link.phase != Phase::Closing || purpose == Purpose::Shutdown {
                    let (token, plan) = self.finish_edit(id);
                    self.reply(token, purpose, result)?;
                    self.restore_connection(plan);
                }
            }
            Frame::Error { id, code } => {
                let (purpose, _) = self.pending.remove(&id).ok_or(Issue::Protocol)?;
                self.last_code = Some(code);
                let issue = Issue::from_operation(code);
                if issue == Issue::Protocol
                    || matches!(
                        purpose,
                        Purpose::Hello | Purpose::Status | Purpose::Shutdown
                    )
                {
                    return Err(issue);
                }
                if self.link.phase == Phase::Closing {
                    return Ok(());
                }
                match purpose {
                    Purpose::SpeedCompare => {
                        self.pending_speed = None;
                        self.speed.running = false;
                        self.speed.job = None;
                        self.speed.error = Some(issue);
                    }
                    Purpose::Test => {
                        self.test_tail.clear();
                        self.pending_test = None;
                        if self.continuing.take().is_some()
                            && let Some(s) = self.series.as_mut()
                        {
                            s.cancelled = true;
                        }
                    }
                    Purpose::Validate
                    | Purpose::Start
                    | Purpose::Stop
                    | Purpose::Pause
                    | Purpose::Recover => {
                        self.paused_edit = None;
                        self.link.next = None;
                        self.link.phase = Phase::Loading;
                        self.queue(Command::Status {}, Purpose::Status);
                    }
                    Purpose::Groups(g) | Purpose::Profiles(g, ..)
                        if g == self.loading.generation =>
                    {
                        self.loading.waiting = false;
                    }
                    _ => {}
                }
                if matches!(issue, Issue::Conflict | Issue::Missing) {
                    self.dirty = true;
                }
                self.issue = Some(issue);
                let (token, plan) = self.finish_edit(id);
                self.effects
                    .push_back(Effect::Failed(token, purpose, issue));
                if issue != Issue::Recovery {
                    self.restore_connection(plan);
                }
            }
        }
        Ok(())
    }

    fn reply(&mut self, id: u64, p: Purpose, result: Reply) -> Checked<()> {
        match (p, result) {
            (
                Purpose::Hello,
                Reply::Hello {
                    version: VERSION,
                    capabilities,
                    max_frame,
                },
            ) if (1..=MAX_FRAME).contains(&max_frame) => {
                self.handshake_complete = true;
                self.capabilities = capabilities;
                self.queue(
                    Command::Subscribe {
                        topics: vec![
                            Topic::State,
                            Topic::Catalog,
                            Topic::Jobs,
                            Topic::Log,
                            Topic::Capture,
                        ],
                    },
                    Purpose::Subscribe,
                );
                self.queue(Command::Status {}, Purpose::Status);
                self.queue(Command::Settings {}, Purpose::Settings);
                self.dirty = true;
            }
            (Purpose::Subscribe | Purpose::Cancel, Reply::Ok) => {}
            (Purpose::Shutdown, Reply::Ok) => self.shutdown_ack = Some(Instant::now()),
            (Purpose::Status, Reply::Status(state)) => {
                if self.link.ready() || self.link.phase == Phase::Loading {
                    self.apply(state);
                }
            }
            (Purpose::Validate, Reply::Ok) => {
                let start = self.link.next.take().ok_or(Issue::Protocol)?;
                self.queue(Command::Start { start }, Purpose::Start);
            }
            (Purpose::Pause, Reply::Status(state)) => {
                self.apply(state);
                let (op, purpose, plan) = self.paused_edit.take().ok_or(Issue::Protocol)?;
                if self.link.runtime.recovery_pending || self.link.running() {
                    let issue = if self.link.running() {
                        Issue::Active
                    } else {
                        Issue::Recovery
                    };
                    self.issue = Some(issue);
                    self.effects
                        .push_back(Effect::Failed(id, Purpose::Pause, issue));
                } else {
                    let edit = self.queue(op, purpose);
                    self.resume = Some((edit, id, plan));
                }
            }
            (Purpose::Stop, Reply::Status(state)) => {
                self.reset_telemetry();
                match self.link.stopped(state) {
                    Ok(Some((command, purpose))) => {
                        self.queue(command, purpose);
                    }
                    Ok(None) => self.clear_archived_selection(),
                    Err(e) => self.issue = Some(e),
                }
            }
            (Purpose::Start, Reply::Status(state)) => {
                if state.profile_id.is_some() && !state.recovery_pending {
                    self.last_confirmed_modes =
                        Some((state.tun, state.system_proxy, state.system_dns));
                }
                if let Some(id) = state.profile_id
                    && !state.recovery_pending
                {
                    self.recent_profile_ids.retain(|i| *i != id);
                    self.recent_profile_ids.insert(0, id);
                    self.recent_profile_ids
                        .truncate(crate::preferences::MAX_RECENT);
                }
                self.apply(state)
            }
            (Purpose::Recover, Reply::Status(state)) => self.apply(state),
            (Purpose::Groups(g), Reply::Groups(groups)) => {
                if self.loading.generation != g {
                    return Ok(());
                }
                self.groups = groups;
                self.loading.groups = self
                    .groups
                    .iter()
                    .filter(|g| g.count > 0)
                    .map(|g| g.id)
                    .collect();
                self.next_page(None);
            }
            (Purpose::Profiles(g, group, offset), Reply::Profiles(items)) => {
                if self.loading.generation != g {
                    return Ok(());
                }
                if items.len() > PAGE as usize || items.iter().any(|r| r.group_id != group) {
                    return Err(Issue::Protocol);
                }
                let n = items.len() as u32;
                if self.loading.active_group != Some(group) {
                    self.loading.active_group = Some(group);
                    self.loading.group_count = 0;
                }
                if self.loading.group_count.saturating_add(items.len()) > MAX_PROFILES
                    || self.loading.profiles.len().saturating_add(items.len()) > MAX_TOTAL_PROFILES
                {
                    return Err(Issue::Protocol);
                }
                self.loading.group_count = self.loading.group_count.saturating_add(items.len());
                self.loading.profiles.extend(items.into_iter().map(|item| {
                    let favorite = self.favorites.contains(&item.id);
                    Profile::from_info(item, favorite)
                }));
                let next_offset = offset.checked_add(n);
                let more = n > 0
                    && next_offset
                        .is_some_and(|off| self.group(group).is_some_and(|v| off < v.count));
                self.next_page(more.then(|| (group, next_offset.unwrap_or(offset))));
            }
            (Purpose::Routes(g), Reply::Routes(routes)) => {
                if self.loading.generation != g {
                    return Ok(());
                }
                self.routes = routes;
                if !self.link.running()
                    && self
                        .link
                        .desired
                        .route_id
                        .is_none_or(|id| self.route(id).is_none())
                {
                    self.link.desired.route_id = self.routes.first().map(|r| r.id);
                }
                self.effects.push_back(Effect::Changed);
            }
            (Purpose::Settings, Reply::Settings(data)) => {
                self.settings = *data;
                if !self.link.running() && !self.settings.mixed_enabled {
                    self.link.desired.system_proxy = false;
                }
                self.ready_settings = true;
            }
            (Purpose::Stats, Reply::Stats(stats)) => {
                if self.link.running() {
                    self.sample(stats);
                }
            }
            (Purpose::Connections(offset), Reply::Connections(rows)) => {
                if !self.link.running() {
                    return Ok(());
                }
                let n = rows.len();
                self.staged_connections.extend(rows);
                if n == PAGE as usize && self.staged_connections.len() < 10_000 {
                    let offset = offset.saturating_add(n as u32);
                    self.queue(
                        Command::Connections {
                            offset,
                            limit: PAGE,
                        },
                        Purpose::Connections(offset),
                    );
                } else {
                    self.connections = std::mem::take(&mut self.staged_connections);
                    self.connection_version += 1;
                }
            }
            (Purpose::SpeedCompare, Reply::Job(job)) => {
                let (_, profile_id, include_direct) = self
                    .pending_speed
                    .take()
                    .filter(|(token, ..)| *token == id)
                    .ok_or(Issue::Protocol)?;
                self.speed.job = Some(job);
                self.speed.profile_id = Some(profile_id);
                self.speed.include_direct = include_direct;
                self.speed.running = true;
                self.jobs.insert(job);
            }
            (Purpose::Test, Reply::Job(job)) => {
                let (_, kind, targets) = self
                    .pending_test
                    .take()
                    .filter(|(token, ..)| *token == id)
                    .ok_or(Issue::Protocol)?;
                if self.continuing.take() == Some(id) {
                    let s = self.series.as_mut().ok_or(Issue::Protocol)?;
                    s.job = job;
                    s.targets.extend(targets);
                    s.finished = false;
                } else {
                    let total = targets.len()
                        + self
                            .test_tail
                            .iter()
                            .map(|cmd| match cmd {
                                Command::Test { ids, .. } => ids.len(),
                                _ => 0,
                            })
                            .sum::<usize>();
                    self.series = Some(Series {
                        total,
                        job,
                        kind,
                        targets,
                        started: now(),
                        finished: false,
                        cancelled: false,
                    });
                    self.test_results.clear();
                }
                self.jobs.insert(job);
            }
            (Purpose::Refresh, Reply::Job(job)) => {
                self.jobs.insert(job);
            }
            (
                Purpose::Hello
                | Purpose::Status
                | Purpose::Validate
                | Purpose::Stop
                | Purpose::Pause
                | Purpose::Start
                | Purpose::Shutdown,
                _,
            ) => return Err(Issue::Protocol),
            (_, reply) => {
                if let (Purpose::RuleSets, Reply::Job(job)) = (p, &reply) {
                    self.jobs.insert(*job);
                }
                if let (Purpose::CheckUpdate(manual), Reply::Job(job)) = (p, &reply) {
                    self.jobs.insert(*job);
                    if !manual {
                        self.silent_jobs.insert(*job);
                    }
                }
                if let (Purpose::DownloadUpdate, Reply::Job(job)) = (p, &reply) {
                    self.jobs.insert(*job);
                }
                if matches!(
                    p,
                    Purpose::Mutate
                        | Purpose::Restore
                        | Purpose::SaveProfile
                        | Purpose::SaveGroup
                        | Purpose::SaveSubscription
                        | Purpose::Prune
                        | Purpose::SaveRoute
                        | Purpose::AddSource
                ) {
                    self.dirty = true;
                }
                if matches!(p, Purpose::SaveSettings | Purpose::Restore) {
                    self.ready_settings = false;
                    self.queue(Command::Settings {}, Purpose::Settings);
                }
                self.effects.push_back(Effect::Reply(id, p, reply));
            }
        }
        Ok(())
    }

    fn next_page(&mut self, next: Option<(Id, u32)>) {
        if let Some((group_id, offset)) =
            next.or_else(|| self.loading.groups.pop_front().map(|id| (id, 0)))
        {
            self.queue(
                Command::Profiles {
                    group_id,
                    offset,
                    limit: PAGE,
                },
                Purpose::Profiles(self.loading.generation, group_id, offset),
            );
        } else {
            // An ID can survive subscription reconciliation. Never overlay a
            // result from the old configuration on its replacement.
            for next in &self.loading.profiles {
                if let Some(old) = self.profile(next.id)
                    && (old.protocol != next.protocol
                        || old.host != next.host
                        || old.port != next.port
                        || old.name != next.name
                        || (old.latency_at > 0 && next.latency_at == 0))
                {
                    self.test_results.remove(&next.id);
                    if let Some(series) = self.series.as_mut() {
                        series.targets.remove(&next.id);
                    }
                }
            }
            self.profiles = Arc::new(std::mem::take(&mut self.loading.profiles));
            self.positions = self
                .profiles
                .iter()
                .enumerate()
                .map(|(i, p)| (p.id, i))
                .collect();
            self.favorites.retain(|id| self.positions.contains_key(id));
            self.test_results
                .retain(|id, _| self.positions.contains_key(id));
            self.loading.waiting = false;
            self.catalog_version += 1;
            if !self.link.running()
                && self
                    .link
                    .selected
                    .is_none_or(|id| self.profile(id).is_none_or(|p| self.is_archived(p)))
            {
                self.link.selected = self.first_active_profile();
            }
        }
    }

    fn first_active_profile(&self) -> Option<Id> {
        self.profiles
            .iter()
            .find(|p| !self.is_archived(p))
            .map(|p| p.id)
    }

    fn apply(&mut self, state: Runtime) {
        if state.profile_id != self.link.runtime.profile_id
            || state.started_at != self.link.runtime.started_at
        {
            self.last_stats_progress = None;
            self.reset_telemetry();
        }
        if state.recovery_pending {
            self.issue = Some(Issue::Recovery);
        }
        self.link.apply(state);
        self.clear_archived_selection();
    }

    fn clear_archived_selection(&mut self) {
        if !self.link.running()
            && self
                .link
                .selected
                .and_then(|id| self.profile(id))
                .is_some_and(|p| self.is_archived(p))
        {
            self.link.selected = self.first_active_profile();
        }
    }

    fn reset_telemetry(&mut self) {
        self.connection_version += 1;
        self.stats = Stats::default();
        self.rates.clear();
        self.connections.clear();
        self.staged_connections.clear();
    }

    fn sample(&mut self, stats: Stats) {
        if stats.at > 0 && self.rates.back().is_none_or(|s| s.at < stats.at) {
            if self.rates.len() >= 60 {
                self.rates.pop_front();
            }
            self.last_stats_progress = Some(Instant::now());
            self.rates.push_back(Rate::from(&stats));
        }
        self.stats = stats;
    }

    pub fn stats_stale(&self) -> bool {
        self.link.phase == Phase::Online
            && self.settings.stats
            && self
                .last_stats_progress
                .is_some_and(|t| t.elapsed() > Duration::from_secs(6))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Pipe {
        sent: std::cell::RefCell<Vec<u64>>,
        frames: VecDeque<Checked<Frame>>,
    }
    impl CoreClient for Pipe {
        fn submit(&self, req: Request) -> Checked<()> {
            self.sent.borrow_mut().push(req.id);
            Ok(())
        }
        fn poll(&mut self) -> Checked<Option<Frame>> {
            self.frames.pop_front().transpose()
        }
        async fn receive(&mut self) -> Checked<Frame> {
            self.frames.pop_front().unwrap_or(Err(Issue::Offline))
        }
    }

    #[test]
    fn window_is_bounded_and_quit_drains_only_dispatched_requests() {
        let mut store = Store::default();
        let mut pipe = Pipe::default();
        for _ in 0..10 {
            store.queue(Command::Status {}, Purpose::Status);
        }
        store.pump(&mut pipe);
        assert_eq!(&*pipe.sent.borrow(), &[1, 2, 3, 4]);
        assert!(!store.has_outgoing());
        store.shutdown();
        for id in 1..=4 {
            assert!(!store.has_outgoing());
            pipe.frames.push_back(Ok(Frame::Response {
                id,
                result: Reply::Status(Runtime::default()),
            }));
            store.pump(&mut pipe);
        }
        assert_eq!(&*pipe.sent.borrow(), &[1, 2, 3, 4, 11]);
        pipe.frames.push_back(Ok(Frame::Response {
            id: 11,
            result: Reply::Ok,
        }));
        store.pump(&mut pipe);
        assert!(!store.exited && store.deadline().is_some());
        pipe.frames.push_back(Err(Issue::Offline));
        store.pump(&mut pipe);
        assert!(store.exited && store.deadline().is_none());
    }

    #[test]
    fn startup_waits_for_ownership_before_sending_queued_commands() {
        let mut store = Store::default();
        let mut pipe = Pipe::default();
        store.start();
        store.queue(Command::Status {}, Purpose::Status);
        store.pump(&mut pipe);
        assert_eq!(&*pipe.sent.borrow(), &[1]);
        assert!(!store.has_outgoing());
        pipe.frames.push_back(Err(Issue::AlreadyRunning));
        store.pump(&mut pipe);
        assert!(store.already_running && store.queue.is_empty());
        assert_eq!(&*pipe.sent.borrow(), &[1]);
    }

    #[test]
    fn early_close_keeps_handshake_and_requires_acknowledgment() {
        let mut store = Store::default();
        let mut pipe = Pipe::default();
        store.start();
        store.shutdown();
        store.pump(&mut pipe);
        assert_eq!(&*pipe.sent.borrow(), &[1]);
        pipe.frames.push_back(Ok(Frame::Response {
            id: 1,
            result: Reply::Hello {
                version: VERSION,
                max_frame: MAX_FRAME,
                capabilities: Capabilities::default(),
            },
        }));
        store.pump(&mut pipe);
        assert_eq!(&*pipe.sent.borrow(), &[1, 2]);
        pipe.frames.push_back(Err(Issue::Offline));
        store.pump(&mut pipe);
        assert!(!store.exited);
        assert_eq!(store.link.phase, Phase::Offline);
        assert_eq!(store.issue, Some(Issue::Offline));
    }

    #[test]
    fn shutdown_has_a_deadline_even_after_reply() {
        let mut store = Store::default();
        store.link.phase = Phase::Closing;
        store.shutdown_ack = Some(Instant::now() - TIMEOUT);
        store.pump(&mut Pipe::default());
        assert_eq!(store.link.phase, Phase::Offline);
        assert_eq!(store.issue, Some(Issue::Timeout));
        assert_eq!(store.deadline(), None);
    }

    #[test]
    fn no_optimistic_connection_and_no_duplicate_start() {
        let mut link = Link::default();
        link.apply(Runtime::default());
        let start = Start {
            profile_id: 0,
            system_proxy: true,
            ..Start::default()
        };
        assert!(matches!(
            link.begin(start.clone()),
            Ok((Command::Validate { .. }, _))
        ));
        assert_eq!(link.phase, Phase::Connecting);
        assert_eq!(link.runtime.profile_id, None);
        assert!(matches!(link.begin(start), Err(Issue::Busy)));
        link.lost();
        assert_eq!(link.phase, Phase::Offline);
        assert_eq!(link.next, None);
    }

    #[test]
    fn switching_requires_confirmed_stop_and_successful_recovery() {
        let mut link = Link::default();
        link.apply(Runtime {
            profile_id: Some(7),
            ..Runtime::default()
        });
        let plan = Start {
            profile_id: 9,
            tun: true,
            ..Start::default()
        };
        assert!(matches!(link.begin(plan), Ok((Command::Stop {}, _))));
        assert_eq!(link.current(), Some(7));
        assert!(matches!(
            link.stopped(Runtime {
                recovery_pending: true,
                ..Runtime::default()
            }),
            Err(Issue::Recovery)
        ));
        assert_eq!(link.next, None);
        assert!(!link.runtime.tun);
    }

    #[test]
    fn active_route_edit_waits_for_stop_and_resumes_after_save() {
        let mut store = Store::default();
        store.link.apply(Runtime {
            profile_id: Some(7),
            route_id: Some(4),
            system_proxy: true,
            ..Default::default()
        });
        let command = Command::Exceptions {
            route_ids: vec![4],
            entries: vec!["domain:example.org".into()],
            remove: false,
        };
        let token = store.pause_for_edit(command, Purpose::Mutate).unwrap();
        assert!(matches!(
            store.queue.pop_front().unwrap().0.command,
            Command::Stop {}
        ));
        assert!(store.queue.is_empty());
        store
            .pending
            .insert(token, (Purpose::Pause, Instant::now()));
        store
            .accept(Frame::Response {
                id: token,
                result: Reply::Status(Runtime::default()),
            })
            .unwrap();
        let (request, purpose) = store.queue.pop_front().unwrap();
        assert!(matches!(request.command, Command::Exceptions { .. }));
        assert!(store.queue.is_empty());
        store.pending.insert(request.id, (purpose, Instant::now()));
        store
            .accept(Frame::Response {
                id: request.id,
                result: Reply::Ok,
            })
            .unwrap();
        assert!(
            matches!(store.effects.pop_front(),Some(Effect::Reply(id,Purpose::Mutate,Reply::Ok)) if id==token)
        );
        assert!(
            matches!(store.queue.pop_front().unwrap().0.command,Command::Validate{start} if start.profile_id==7&&start.route_id==Some(4)&&start.system_proxy)
        );
        assert_eq!(store.link.phase, Phase::Connecting);
    }

    #[test]
    fn recovery_or_disconnect_clears_deferred_settings() {
        for lost in [true, false] {
            let mut store = Store::default();
            store.link.apply(Runtime {
                profile_id: Some(7),
                ..Default::default()
            });
            let token = store
                .pause_for_edit(
                    Command::SetSettings {
                        settings: Box::default(),
                    },
                    Purpose::SaveSettings,
                )
                .unwrap();
            store.queue.clear();
            if lost {
                store.offline(Issue::Offline);
            } else {
                store
                    .pending
                    .insert(token, (Purpose::Pause, Instant::now()));
                store
                    .accept(Frame::Response {
                        id: token,
                        result: Reply::Status(Runtime {
                            recovery_pending: true,
                            ..Default::default()
                        }),
                    })
                    .unwrap();
                assert_eq!(store.issue, Some(Issue::Recovery));
            }
            assert!(!store.has_outgoing() && store.paused_edit.is_none() && store.resume.is_none());
        }
    }

    #[test]
    fn interrupted_session_drops_pending_mutations() {
        let mut store = Store::default();
        store.queue(Command::DeleteProfiles { ids: vec![42] }, Purpose::Mutate);
        store.offline(Issue::Offline);
        assert!(store.queue.is_empty());
        assert_eq!(store.link.phase, Phase::Offline);
        assert!(
            store
                .accept(Frame::Response {
                    id: 1,
                    result: Reply::Ok
                })
                .is_err()
        );
    }

    #[test]
    fn shutdown_error_goes_offline_instead_of_reloading() {
        let mut store = Store::default();
        let mut pipe = Pipe::default();
        store.link.phase = Phase::Idle;
        store.shutdown();
        store.pump(&mut pipe);
        pipe.frames.push_back(Ok(Frame::Error {
            id: 1,
            code: Error::Internal,
        }));
        store.pump(&mut pipe);
        assert_eq!(store.link.phase, Phase::Offline);
        assert_eq!(store.issue, Some(Issue::Storage));
        assert!(store.queue.is_empty());
    }

    #[test]
    fn catalog_reload_prunes_stale_test_results() {
        let mut store = Store::default();
        store.test_results.insert(
            1,
            TestResult {
                profile_id: 1,
                ..TestResult::default()
            },
        );
        store.test_results.insert(
            99,
            TestResult {
                profile_id: 99,
                ..TestResult::default()
            },
        );
        store.loading.profiles.push(Profile {
            id: 1,
            group: 1,
            name: "Keep".into(),
            protocol: "socks".into(),
            host: "example.org".into(),
            port: 1080,
            country: String::new(),
            latency: None,
            unavailable: false,
            traffic: 0,
            favorite: false,
            ..Default::default()
        });
        store.next_page(None);
        assert!(store.test_results.contains_key(&1));
        assert!(!store.test_results.contains_key(&99));
        let mut changed = store.profiles[0].clone();
        changed.host = "changed.example".into();
        store.loading.profiles.push(changed);
        store.next_page(None);
        assert!(store.test_results.is_empty());
    }

    #[test]
    fn resync_on_event_gap_and_bounded_graph() {
        let mut store = Store::default();
        store
            .accept(Frame::Event {
                sequence: 4,
                event: Event::Catalog,
            })
            .unwrap();
        assert!(store.pending(Purpose::Status));
        // Repeated sequence gaps must not multiply queued resync commands.
        for seq in (6..200).step_by(2) {
            store
                .accept(Frame::Event {
                    sequence: seq,
                    event: Event::Catalog,
                })
                .unwrap();
        }
        assert_eq!(store.queue.len(), 2);
        for at in 1..=100 {
            store.sample(Stats {
                at,
                ..Stats::default()
            });
        }
        assert_eq!(store.rates.len(), 60);
        assert_eq!(store.rates.front().unwrap().at, 41);
    }

    #[test]
    fn only_confirmed_starts_enter_bounded_recents() {
        let mut store = Store::default();
        let status = |profile_id| {
            Reply::Status(Runtime {
                profile_id,
                ..Default::default()
            })
        };
        store.reply(1, Purpose::Recover, status(Some(77))).unwrap();
        store.reply(2, Purpose::Start, status(None)).unwrap();
        assert!(store.recent_profile_ids.is_empty());
        for id in (1..=40).chain([30]) {
            store.reply(3, Purpose::Start, status(Some(id))).unwrap();
        }
        assert_eq!(
            store.recent_profile_ids.len(),
            crate::preferences::MAX_RECENT
        );
        assert_eq!(&store.recent_profile_ids[..2], &[30, 40]);
        assert_eq!(
            store
                .recent_profile_ids
                .iter()
                .filter(|&&id| id == 30)
                .count(),
            1
        );
    }
    #[test]
    fn large_test_waits_for_each_job_and_ignores_late_results() {
        let mut store = Store::default();
        let token = store.queue(
            Command::Test {
                ids: (0..=MAX_PROFILES as Id).collect(),
                kind: TestKind::Tcp,
                url: None,
            },
            Purpose::Test,
        );
        assert_eq!(store.test_tail.len(), 1);
        store.reply(token, Purpose::Test, Reply::Job(10)).unwrap();
        store
            .accept(Frame::Event {
                sequence: 1,
                event: Event::Finished {
                    job_id: 10,
                    error: None,
                    changes: None,
                },
            })
            .unwrap();
        assert!(store.test_tail.is_empty());
        store
            .reply(token + 1, Purpose::Test, Reply::Job(11))
            .unwrap();
        assert_eq!(
            store.series.as_ref().unwrap().targets.len(),
            MAX_PROFILES + 1
        );
        store
            .accept(Frame::Event {
                sequence: 2,
                event: Event::Test {
                    job_id: 10,
                    result: TestResult::default(),
                },
            })
            .unwrap();
        assert!(store.test_results.is_empty());
    }
    #[test]
    fn recommendation_requires_one_completed_fresh_job() {
        let mut store = Store::default();
        store.groups.push(GroupInfo {
            id: 2,
            name: String::new(),
            subscribed: true,
            archived: false,
            count: 2,
            last_update: 0,
            quota: Default::default(),
        });
        store.profiles = Arc::new(vec![
            Profile {
                id: 1,
                group: 2,
                ..Default::default()
            },
            Profile {
                id: 2,
                group: 2,
                ..Default::default()
            },
        ]);
        store.positions = HashMap::from([(1, 0), (2, 1)]);
        let at = now();
        assert_eq!(store.best_now(2, at), None);
        let mut seq = 0;
        for (job, kind) in [(1, TestKind::Tcp), (2, TestKind::Url)] {
            let token = store.queue(
                Command::Test {
                    ids: vec![1, 2],
                    kind,
                    url: None,
                },
                Purpose::Test,
            );
            store.reply(token, Purpose::Test, Reply::Job(job)).unwrap();
            for (job_id, profile_id, ms) in [(1, 1, 1), (job, 2, 35)] {
                seq += 1;
                store
                    .accept(Frame::Event {
                        sequence: seq,
                        event: Event::Test {
                            job_id,
                            result: TestResult {
                                profile_id,
                                latency_ms: Some(ms),
                                ..Default::default()
                            },
                        },
                    })
                    .unwrap();
            }
            assert_eq!(store.best_now(2, now()), None);
            seq += 1;
            store
                .accept(Frame::Event {
                    sequence: seq,
                    event: Event::Finished {
                        job_id: job,
                        error: None,
                        changes: None,
                    },
                })
                .unwrap();
            assert_eq!(
                store.best_now(2, now()),
                if job == 1 {
                    Some((1, 1))
                } else {
                    Some((2, 35))
                }
            );
            assert_eq!(store.best_now(2, now() + FRESH_SECONDS + 1), None);
        }
        store.groups[0].archived = true;
        assert_eq!(store.best_now(2, now()), None);
    }
    #[test]
    fn test_results_map_is_bounded_on_event_spam() {
        let mut store = Store {
            series: Some(Series {
                total: MAX_TOTAL_PROFILES,
                job: 1,
                kind: TestKind::Tcp,
                targets: (0..=MAX_TOTAL_PROFILES as Id + 25).collect(),
                started: now(),
                finished: false,
                cancelled: false,
            }),
            ..Default::default()
        };
        for n in 0..=(MAX_TOTAL_PROFILES as Id + 25) {
            store
                .accept(Frame::Event {
                    sequence: n as u64 + 1,
                    event: Event::Test {
                        job_id: 1,
                        result: TestResult {
                            profile_id: n,
                            ..Default::default()
                        },
                    },
                })
                .unwrap();
        }
        assert_eq!(store.test_results.len(), MAX_TOTAL_PROFILES);
    }

    #[test]
    fn profile_limit_is_enforced_per_group_with_total_ceiling() {
        let mut store = Store {
            loading: Loading {
                generation: 1,
                waiting: true,
                groups: VecDeque::from([2]),
                ..Loading::default()
            },
            ..Default::default()
        };
        store
            .accept(Frame::Response {
                id: 0,
                result: Reply::Ok,
            })
            .ok();
        let make_batch = |group_id: Id, start: Id, count: usize| {
            (0..count)
                .map(|i| ProfileInfo {
                    id: start + i as Id,
                    group_id,
                    name: format!("N{}", start + i as Id),
                    kind: Protocol::Socks,
                    server: Some("example.org".into()),
                    port: Some(1080),
                    latency_ms: None,
                    latency_at: 123456,
                    upload: 0,
                    download: 0,
                    country: None,
                    exit_ip: None,
                    download_bps: None,
                    upload_bps: None,
                })
                .collect::<Vec<_>>()
        };
        store.groups = vec![
            GroupInfo {
                id: 1,
                name: "G1".into(),
                archived: false,
                subscribed: false,
                last_update: 0,
                count: 6_000,
                quota: Quota::default(),
            },
            GroupInfo {
                id: 2,
                name: "G2".into(),
                archived: false,
                subscribed: false,
                last_update: 0,
                count: 6_000,
                quota: Quota::default(),
            },
        ];
        // Load 6,000 profiles in group 1 and 6,000 in group 2 (12,000 total > MAX_PROFILES).
        let mut next_id = 1;
        for gid in [1, 2] {
            let mut offset = 0u32;
            while (offset as usize) < 6_000 {
                let batch_len = (6_000 - offset as usize).min(PAGE as usize);
                store
                    .reply(
                        1,
                        Purpose::Profiles(1, gid, offset),
                        Reply::Profiles(make_batch(gid, next_id, batch_len)),
                    )
                    .unwrap();
                next_id += batch_len as Id;
                offset += batch_len as u32;
            }
        }
        assert_eq!(store.profiles.len(), 12_000);
        assert_eq!(store.profiles[0].latency_at, 123456);

        // Exceeding MAX_PROFILES within a single group must fail with Protocol.
        let mut store2 = Store {
            loading: Loading {
                generation: 1,
                waiting: true,
                active_group: Some(1),
                group_count: MAX_PROFILES,
                ..Loading::default()
            },
            ..Default::default()
        };
        assert_eq!(
            store2.reply(
                1,
                Purpose::Profiles(1, 1, MAX_PROFILES as u32),
                Reply::Profiles(make_batch(1, 50_000, 1)),
            ),
            Err(Issue::Protocol)
        );
    }

    #[test]
    fn speed_completion_never_emits_a_generic_toast_or_catalog_refresh() {
        for (sample_error, job_error) in [
            (None, None),
            (Some(Error::Timeout), None),
            (None, Some(Error::Timeout)),
            (None, Some(Error::Cancelled)),
        ] {
            let mut store = Store {
                pending_speed: Some((1, 7, true)),
                ..Store::default()
            };
            store
                .reply(1, Purpose::SpeedCompare, Reply::Job(42))
                .unwrap();
            store
                .accept(Frame::Event {
                    sequence: 1,
                    event: Event::Speed {
                        job_id: 42,
                        sample: SpeedSample {
                            phase: SpeedPhase::Direct,
                            latency_ms: Some(26),
                            download_bps: sample_error.is_none().then_some(70_000_000),
                            upload_bps: Some(49_600_000),
                            error: sample_error,
                            ..Default::default()
                        },
                    },
                })
                .unwrap();
            store
                .accept(Frame::Event {
                    sequence: 2,
                    event: Event::Finished {
                        job_id: 42,
                        error: job_error,
                        changes: None,
                    },
                })
                .unwrap();
            assert!(!store.speed.running && store.speed.job.is_none());
            assert!(!store.jobs.contains(&42));
            let sample = store.speed.direct.as_ref().unwrap();
            assert_eq!(sample.latency_ms, Some(26));
            assert_eq!(sample.error, sample_error);
            assert_eq!(store.speed.error, job_error.map(Issue::from_operation));
            assert_eq!(store.issue, None);
            assert!(!store.dirty && store.effects.is_empty());

            store.jobs.insert(43);
            store
                .accept(Frame::Event {
                    sequence: 3,
                    event: Event::Finished {
                        job_id: 43,
                        error: None,
                        changes: None,
                    },
                })
                .unwrap();
            assert!(store.dirty);
            assert!(matches!(
                store.effects.pop_front(),
                Some(Effect::Event(Event::Finished { job_id: 43, .. }))
            ));
        }
    }

    #[test]
    fn timeout_origin_distinguishes_unknown_jobs_and_command_timeouts() {
        assert_eq!(Issue::from(Error::Timeout), Issue::Timeout);
        assert_eq!(
            Issue::from_operation(Error::Timeout),
            Issue::OperationTimeout
        );
        let mut store = Store::default();
        store.link.phase = Phase::Online;
        store
            .accept(Frame::Event {
                sequence: 1,
                event: Event::Finished {
                    job_id: 99_999,
                    error: Some(Error::Timeout),
                    changes: None,
                },
            })
            .unwrap();
        assert_eq!(store.issue, None);

        store.jobs.insert(42);
        store
            .accept(Frame::Event {
                sequence: 2,
                event: Event::Finished {
                    job_id: 42,
                    error: Some(Error::Timeout),
                    changes: None,
                },
            })
            .unwrap();
        assert_eq!(store.issue, Some(Issue::OperationTimeout));

        store.pending.insert(7, (Purpose::Validate, Instant::now()));
        store
            .accept(Frame::Error {
                id: 7,
                code: Error::Timeout,
            })
            .unwrap();
        assert_eq!(store.issue, Some(Issue::OperationTimeout));
    }
}
