use crate::remaining;
use crate::{Engines, Prepared, Reservations, Running};
use serde_json::json;
use std::sync::{Mutex, TryLockError};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use vaelis_config::{Catalog, PortAllocator, endpoint};
use vaelis_model::*;
use vaelis_net::{DownloadProvider, TransferIssue, UploadSize};
use vaelis_sys::ProbeInterface;

pub struct ProbePlan {
    target: Target,
    route: Option<ProbeRoute>,
    id: Id,
    kind: TestKind,
    timeout: Duration,
}
enum Target {
    Tcp(String, u16, String),
    ThroughProxy(Box<Prepared>, Secret, MixedAuth),
}

/// Run tests in isolated, ephemeral listeners. Never change OS settings, use
/// the user's selected route or count synthetic traffic toward profile totals.
pub fn prepare_probe(
    db: &dyn Catalog,
    id: Id,
    kind: TestKind,
    url: Option<&Secret>,
    settings: &Settings,
) -> Result<ProbePlan> {
    let target = if kind == TestKind::Tcp {
        let (_, profile) = db.profile(id)?;
        let (host, port) = endpoint(&profile).ok_or(Error::Unsupported)?;
        Target::Tcp(host.to_owned(), port, settings.dns.direct.clone())
    } else {
        let url = match (url, kind) {
            (Some(s), _) => s.clone(),
            (None, TestKind::Download) => Secret(vaelis_net::SPEED_DOWNLOAD.into()),
            (None, TestKind::Upload) => Secret(vaelis_net::SPEED_UPLOAD.into()),
            (None, TestKind::Url) => Secret(settings.test_url.clone()),
            _ => return Err(Error::InvalidUrl),
        };
        remote_url(&url.0)?;
        let auth = MixedAuth {
            username: Secret("throne".into()),
            password: Reservations::default().secret()?,
        };
        let mut s = Settings {
            mixed_port: 0,
            mixed_auth: Some(auth.clone()),
            stats: false,
            dns: settings.dns.clone(),
            tls: settings.tls.clone(),
            mozilla_certs: settings.mozilla_certs,
            ..Settings::default()
        };
        s.dns.listen_port = None;
        s.dns.fake_ip = false;
        s.dns.answers.clear();
        let start = Start {
            profile_id: id,
            ..Start::default()
        };
        let route = Route {
            name: "Test".into(),
            auto_detect_interface: Some(true),
            ..Route::default()
        };
        let config = Prepared::new(db, &s, &start, &route)?;
        Target::ThroughProxy(Box::new(config), url, auth)
    };
    Ok(ProbePlan {
        target,
        route: None,
        id,
        kind,
        timeout: Duration::from_millis(settings.test_timeout_ms.into()),
    })
}
pub(crate) fn bind_xray_outbounds(plan: &mut vaelis_config::Plan, name: &str) {
    for config in &mut plan.xray {
        for node in config["outbounds"].as_array_mut().into_iter().flatten() {
            // Loopback return bridges and chained hops do not dial the WAN.
            if node["protocol"] != "blackhole"
                && !(node["protocol"] == "socks"
                    && node["settings"]["servers"][0]["address"] == "127.0.0.1"
                    && node["tag"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("return-")))
                && node["streamSettings"]["sockopt"]["dialerProxy"].is_null()
            {
                node["streamSettings"]["sockopt"]["interface"] = name.into();
            }
        }
    }
}

fn bind_config(plan: &mut vaelis_config::Plan, name: &str) {
    let route = &mut plan.sing["route"];
    if let Some(fields) = route.as_object_mut() {
        fields.remove("auto_detect_interface");
    }
    route["default_interface"] = name.into();
    bind_xray_outbounds(plan, name);
}

/// Shared by the TCP workers of one batch on one physical interface.
#[derive(Clone)]
pub struct ProbeRoute {
    interface: ProbeInterface,
    resolver: Arc<Mutex<Option<Running>>>,
}

impl ProbeRoute {
    pub fn refresh(slot: &mut Option<Self>, interface: ProbeInterface) {
        if slot.as_ref().is_none_or(|old| old.interface != interface) {
            *slot = Some(Self {
                interface,
                resolver: Arc::default(),
            });
        }
    }

    fn controller(
        &self,
        engines: &Engines,
        direct: &str,
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> Result<vaelis_net::Control> {
        // Waiting for another worker's cold start consumes our own budget.
        // Never cache a timed-out initialization for the rest of the batch.
        let mut slot = loop {
            remaining(deadline, cancel)?;
            match self.resolver.try_lock() {
                Ok(guard) => break guard,
                Err(TryLockError::WouldBlock) => crate::pause(deadline, cancel)?,
                Err(TryLockError::Poisoned(_)) => return Err(Error::Internal),
            }
        };
        if slot.is_none() {
            let dns = vaelis_config::probe_dns(direct, || self.interface.dns_server())?;
            let plan = resolver_plan(dns, self.interface.name())?;
            *slot = Some(engines.start_until(plan, cancel, Some(deadline))?);
        }
        remaining(deadline, cancel)?;
        slot.as_mut()
            .ok_or(Error::Internal)?
            .authenticated()
            .cloned()
    }
}

fn resolver_plan(dns: serde_json::Value, interface: &str) -> Result<Prepared> {
    let mut reservations = Reservations::default();
    let controller = reservations.reserve(0)?;
    let bearer = reservations.secret()?;
    let sing = json!({
        "log":{"disabled":true},"dns":dns,"inbounds":[],
        "outbounds":[{"type":"direct","tag":"direct"}],
        "route":{"default_interface":interface,"final":"direct"},
        "experimental":{"clash_api":{"external_controller":format!("127.0.0.1:{controller}"),"secret":bearer.0}}
    });
    let plan = vaelis_config::Plan {
        sing,
        xray: vec![],
        mixed_port: None,
        controller,
        bearer,
        selector: None,
        selector_members: vec![],
        profiles: Default::default(),
        tags: Default::default(),
    };
    Ok(Prepared {
        plan,
        reservations,
        needs_privileges: false,
        aggregate: None,
    })
}

fn direct_speed(direct: &str) -> Result<(Prepared, MixedAuth)> {
    let iface = ProbeInterface::current()?;
    let dns = vaelis_config::probe_dns(direct, || iface.dns_server())?;
    let mut prepared = resolver_plan(dns, iface.name())?;
    let port = prepared.reservations.reserve(0)?;
    let auth = MixedAuth {
        username: Secret("speed".into()),
        password: prepared.reservations.secret()?,
    };
    let plan = &mut prepared.plan;
    plan.mixed_port = Some(port);
    plan.sing["inbounds"] = json!([{"type":"mixed","listen":"127.0.0.1","listen_port":port,
        "users":[{"username":auth.username.0,"password":auth.password.0}]}]);
    plan.sing["outbounds"][0]["bind_interface"] = iface.name().into();
    plan.sing["route"]["default_domain_resolver"] = "dns-direct".into();
    plan.sing["route"]["rules"] =
        json!([{"action":"resolve"},{"ip_is_private":true,"action":"reject"}]);
    Ok((prepared, auth))
}

/// Start an ephemeral authenticated local listener bound directly to the
/// physical interface so subscription updates can bypass an active VPN tunnel.
pub fn direct_listener(
    engines: &Engines,
    direct: &str,
    cancel: &AtomicBool,
) -> Result<(Running, u16, MixedAuth)> {
    let deadline = Instant::now() + Duration::from_secs(12);
    remaining(deadline, cancel)?;
    let (prepared, auth) = direct_speed(direct)?;
    let proxy = engines.start_until(prepared, cancel, Some(deadline))?;
    let port = proxy.port().ok_or(Error::Internal)?;
    Ok((proxy, port, auth))
}

fn bps(bytes: u64, ms: u64) -> u64 {
    bytes.saturating_mul(8000) / ms.max(1)
}

// IPC v1 carries one error. Prefer cancellation and local/authentication
// failures over incidental provider timeouts while retaining successful rates.
fn retain_error(sample: &mut SpeedSample, error: Error) {
    if sample.error.is_none()
        || error == Error::Cancelled
        || (matches!(sample.error, Some(Error::Timeout | Error::Network))
            && !matches!(error, Error::Timeout | Error::Network))
    {
        sample.error = Some(error);
    }
}

fn record_speed(sample: &mut SpeedSample, kind: TestKind, result: Result<TestResult>) {
    match result {
        Err(e) => {
            retain_error(sample, e);
        }
        Ok(r) => match kind {
            TestKind::Url => sample.latency_ms = r.latency_ms,
            TestKind::Download => {
                sample.download_bytes = r.bytes.down;
                sample.download_bps = Some(bps(r.bytes.down, r.elapsed_ms));
            }
            TestKind::Upload => {
                sample.upload_bytes = r.bytes.up;
                sample.upload_bps = Some(bps(r.bytes.up, r.elapsed_ms));
            }
            _ => unreachable!(),
        },
    }
}

type DownloadAttempt = Result<std::result::Result<TestResult, TransferIssue>>;

const TRANSFER_BUDGET: Duration = Duration::from_secs(12);
const COMPLETION_MARGIN: Duration = Duration::from_millis(200);
const MIN_ATTEMPT: Duration = Duration::from_millis(750);

fn download_with_retry(
    custom: Option<&Secret>,
    cancel: &AtomicBool,
    mut remaining_budget: impl FnMut() -> Result<Duration>,
    mut attempt: impl FnMut(DownloadProvider, Duration, Duration) -> DownloadAttempt,
) -> Result<TestResult> {
    let providers: &[_] = if custom.is_some() {
        &[DownloadProvider::Custom]
    } else {
        &DownloadProvider::BUILTIN
    };
    let mut last_error = Error::Timeout;
    for &provider in providers {
        if cancel.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        let left = remaining_budget()?;
        if left < MIN_ATTEMPT {
            break;
        }
        let budget = match provider {
            DownloadProvider::CacheFly => left.min(Duration::from_secs(6)),
            DownloadProvider::Cloudflare => left.min(Duration::from_secs(4)),
            _ => left,
        };
        let outcome = attempt(provider, budget, budget - COMPLETION_MARGIN);
        if cancel.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        match outcome {
            Ok(Err(TransferIssue::RetryableDownload(e))) | Err(e @ Error::Timeout) => {
                last_error = e
            }
            result => return result?.map_err(TransferIssue::into_error),
        }
    }
    Err(last_error)
}

fn upload_with_retry(
    custom: Option<&Secret>,
    cancel: &AtomicBool,
    mut remaining_budget: impl FnMut() -> Result<Duration>,
    mut attempt: impl FnMut(UploadSize, Duration, Duration) -> Result<TestResult>,
) -> Result<TestResult> {
    for size in [UploadSize::Normal, UploadSize::SlowLink] {
        if cancel.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        let left = remaining_budget()?;
        if left < MIN_ATTEMPT {
            return Err(Error::Timeout);
        }
        let primary = custom.is_none() && size == UploadSize::Normal;
        let budget = if primary {
            // Reserve five seconds even if setup has already consumed some time.
            left.saturating_sub(Duration::from_secs(5))
                .min(Duration::from_secs(7))
        } else {
            left
        };
        if budget < MIN_ATTEMPT {
            return Err(Error::Timeout);
        }
        let result = attempt(size, budget, budget - COMPLETION_MARGIN);
        if cancel.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        if !primary || !matches!(result, Err(Error::Timeout)) {
            return result;
        }
    }
    Err(Error::Timeout)
}

impl ProbePlan {
    pub fn speed(
        vpn: Option<Self>,
        engines: &Engines,
        direct: &str,
        custom: Option<&Secret>,
        cancel: &AtomicBool,
    ) -> SpeedSample {
        let start = Instant::now();
        let startup_deadline = start + Duration::from_secs(15);
        let phase = if vpn.is_some() {
            SpeedPhase::Vpn
        } else {
            SpeedPhase::Direct
        };
        let id = vpn.as_ref().map_or(0, |p| p.id);
        let mut sample = SpeedSample {
            phase,
            ..Default::default()
        };
        let result = (|| -> Result<()> {
            remaining(startup_deadline, cancel)?;
            let (prepared, auth) = match vpn {
                None => direct_speed(direct)?,
                Some(plan) => {
                    let Target::ThroughProxy(mut p, _, auth) = plan.target else {
                        return Err(Error::Internal);
                    };
                    let iface = ProbeInterface::current()?;
                    bind_config(&mut p.plan, iface.name());
                    (*p, auth)
                }
            };
            let proxy = engines.start_until(prepared, cancel, Some(startup_deadline))?;
            let port = proxy.port().ok_or(Error::Internal)?;
            let agent = vaelis_net::proxy_agent(port, &auth, Duration::from_secs(12))?;
            // Only SPEED_LATENCY can reuse this connection. Transfers use other origins.
            if custom.is_none() {
                let warm_deadline = Instant::now() + Duration::from_secs(2);
                let warm_timeout = remaining(warm_deadline, cancel)?;
                let warm_agent = agent.clone();
                let _ = interruptible(cancel, warm_timeout, move |flag| {
                    vaelis_net::probe_with_agent(
                        &warm_agent,
                        id,
                        TestKind::Url,
                        vaelis_net::SPEED_LATENCY,
                        warm_timeout,
                        flag,
                    )
                });
            }

            // Independent per-metric budgets prevent a slow download from starving upload.
            let lat_deadline = Instant::now() + Duration::from_secs(5);
            let lat_timeout = remaining(lat_deadline, cancel)?;
            let lat_agent = agent.clone();
            let lat_url = custom.cloned();
            let latency = interruptible(cancel, lat_timeout, move |flag| {
                vaelis_net::probe_with_agent(
                    &lat_agent,
                    id,
                    TestKind::Url,
                    lat_url
                        .as_ref()
                        .map_or(vaelis_net::SPEED_LATENCY, |s| s.0.as_str()),
                    lat_timeout,
                    flag,
                )
            });
            record_speed(&mut sample, TestKind::Url, latency);

            let dl_deadline = Instant::now() + TRANSFER_BUDGET;
            let dl_result = download_with_retry(
                custom,
                cancel,
                || remaining(dl_deadline, cancel),
                |provider, budget, io_budget| {
                    let attempt_deadline = dl_deadline.min(Instant::now() + budget);
                    let dl_agent = vaelis_net::proxy_agent(port, &auth, budget)?;
                    let url = custom.cloned();
                    let budget = remaining(attempt_deadline, cancel)?;
                    interruptible(cancel, budget, move |flag| {
                        Ok(vaelis_net::speed_download_attempt(
                            &dl_agent,
                            id,
                            provider,
                            url.as_ref(),
                            io_budget.min(
                                remaining(attempt_deadline, flag)?
                                    .saturating_sub(COMPLETION_MARGIN),
                            ),
                            flag,
                        ))
                    })
                },
            );
            record_speed(&mut sample, TestKind::Download, dl_result);

            let ul_deadline = Instant::now() + TRANSFER_BUDGET;
            let ul_result = upload_with_retry(
                custom,
                cancel,
                || remaining(ul_deadline, cancel),
                |size, budget, io_budget| {
                    let attempt_deadline = ul_deadline.min(Instant::now() + budget);
                    let ul_agent = vaelis_net::proxy_agent(port, &auth, budget)?;
                    let url = custom.cloned();
                    let budget = remaining(attempt_deadline, cancel)?;
                    interruptible(cancel, budget, move |flag| {
                        vaelis_net::speed_upload_sized(
                            &ul_agent,
                            id,
                            url.as_ref()
                                .map_or(vaelis_net::SPEED_UPLOAD, |s| s.0.as_str()),
                            size,
                            io_budget.min(
                                remaining(attempt_deadline, flag)?
                                    .saturating_sub(COMPLETION_MARGIN),
                            ),
                            flag,
                        )
                    })
                },
            );
            record_speed(&mut sample, TestKind::Upload, ul_result);
            Ok(())
        })();
        if let Err(e) = result {
            retain_error(&mut sample, e);
        }
        sample.elapsed_ms = start.elapsed().as_millis() as u64;
        sample
    }

    pub fn on_route(mut self, route: Option<&ProbeRoute>) -> Self {
        if let (Some(iface), Target::ThroughProxy(p, _, _)) = (route, &mut self.target) {
            bind_config(&mut p.plan, iface.interface.name());
        }
        self.route = route.cloned();
        self
    }

    pub fn run(self, engines: &Engines, cancel: &AtomicBool) -> TestResult {
        let t = Instant::now();
        let result = (|| -> Result<TestResult> {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            match self.target {
                Target::Tcp(host, port, direct) => {
                    let deadline = t + self.timeout;
                    let resolver = match &self.route {
                        Some(route) if host.parse::<std::net::IpAddr>().is_err() => {
                            Some(route.controller(engines, &direct, cancel, deadline)?)
                        }
                        _ => None,
                    };
                    let interface = self.route.as_ref().map(|r| r.interface.clone());
                    let ms = interruptible(cancel, remaining(deadline, cancel)?, move |flag| {
                        vaelis_net::tcp_latency_on(
                            &host,
                            port,
                            remaining(deadline, flag)?,
                            flag,
                            interface.as_ref(),
                            resolver.as_ref(),
                        )
                    })?;
                    Ok(TestResult {
                        profile_id: self.id,
                        latency_ms: Some(ms),
                        elapsed_ms: t.elapsed().as_millis() as u64,
                        ..TestResult::default()
                    })
                }
                Target::ThroughProxy(p, url, auth) => {
                    let proxy = engines.start(*p, cancel)?;
                    let port = proxy.port().ok_or(Error::Internal)?;
                    interruptible(cancel, self.timeout, move |flag| {
                        vaelis_net::probe(
                            port,
                            &auth,
                            self.id,
                            self.kind,
                            &url.0,
                            self.timeout,
                            flag,
                        )
                    })
                }
            }
        })();
        if !cancel.load(Ordering::Relaxed)
            && let Ok(result) = result
        {
            return result;
        }
        TestResult {
            profile_id: self.id,
            error: Some(if cancel.load(Ordering::Relaxed) {
                Error::Cancelled
            } else {
                result.err().unwrap_or(Error::Internal)
            }),
            elapsed_ms: t.elapsed().as_millis() as u64,
            ..TestResult::default()
        }
    }
}

// The OS resolver and a blocking TLS read may outlive cancellation. Keep the
// engine on the supervising thread so it is always killed and reaped promptly.
// Every outstanding blocking call, including a cancelled one, holds a slot.
fn interruptible<T: Send + 'static>(
    cancel: &AtomicBool,
    timeout: Duration,
    operation: impl FnOnce(&AtomicBool) -> Result<T> + Send + 'static,
) -> Result<T> {
    static PENDING: AtomicUsize = AtomicUsize::new(0);
    struct Slot;
    impl Drop for Slot {
        fn drop(&mut self) {
            PENDING.fetch_sub(1, Ordering::AcqRel);
        }
    }
    if cancel.load(Ordering::Acquire) {
        return Err(Error::Cancelled);
    }
    let pending = PENDING.fetch_add(1, Ordering::AcqRel);
    let slot = Slot;
    if pending >= 20 {
        return Err(Error::Busy);
    }
    let (tx, rx) = mpsc::sync_channel(1);
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let start = Instant::now();
    std::thread::Builder::new()
        .name("probe-io".into())
        .spawn(move || {
            let _slot = slot;
            if !flag.load(Ordering::Acquire) {
                let _ = tx.send(operation(&flag));
            }
        })
        .map_err(|_| Error::Unavailable)?;
    loop {
        if cancel.load(Ordering::Acquire) {
            stop.store(true, Ordering::Release);
            return Err(Error::Cancelled);
        }
        if start.elapsed() >= timeout {
            // A worker can have published a terminal result between the last poll and now.
            if let Ok(result) = rx.try_recv() {
                return result;
            }
            stop.store(true, Ordering::Release);
            return Err(Error::Timeout);
        }
        let wait = timeout
            .saturating_sub(start.elapsed())
            .min(Duration::from_millis(25));
        match rx.recv_timeout(wait) {
            Ok(result) => return result,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(Error::Internal),
            Err(mpsc::RecvTimeoutError::Timeout) => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SingleCatalog {
        group: Group,
        profile: Profile,
    }
    impl Catalog for SingleCatalog {
        fn group(&self, id: Id) -> Result<Group> {
            (id == 1).then(|| self.group.clone()).ok_or(Error::NotFound)
        }
        fn profile(&self, id: Id) -> Result<(Id, Profile)> {
            (id == 1)
                .then(|| (1, self.profile.clone()))
                .ok_or(Error::NotFound)
        }
        fn members(&self, _group: Id) -> Result<Vec<ProfileInfo>> {
            Ok(vec![])
        }
    }

    #[test]
    fn full_xray_probe_binds_provider_tags_and_keeps_bridge_local() {
        let profile = vaelis_config::from_value(serde_json::json!({
            "remarks":"Example",
            "outbounds":[
                {"protocol":"socks","tag":"return-provider","settings":{"servers":[{"address":"edge.example.org","port":443}]},"streamSettings":{}},
                {"protocol":"freedom","tag":"direct"},
                {"protocol":"blackhole","tag":"block"}
            ]
        })).unwrap();
        let db = SingleCatalog {
            group: Group {
                name: "Default".into(),
                ..Group::default()
            },
            profile,
        };
        let settings = Settings::default();
        assert!(matches!(
            prepare_probe(&db, 1, TestKind::Tcp, None, &settings),
            Err(Error::Unsupported)
        ));
        let plan = prepare_probe(&db, 1, TestKind::Url, None, &settings).unwrap();
        let Target::ThroughProxy(mut prepared, _, _) = plan.target else {
            panic!("expected proxy target")
        };
        bind_config(&mut prepared.plan, "Ethernet");
        let config = &prepared.plan.xray[0];
        assert_eq!(config["log"]["loglevel"], "none");
        assert_eq!(config["inbounds"][0]["listen"], "127.0.0.1");
        assert_eq!(config["inbounds"][0]["settings"]["auth"], "password");
        for i in [0, 1] {
            assert_eq!(
                config["outbounds"][i]["streamSettings"]["sockopt"]["interface"],
                "Ethernet"
            );
        }
        assert!(config["outbounds"][2].get("streamSettings").is_none());
        let nodes = prepared.plan.xray[0]["outbounds"].as_array_mut().unwrap();
        nodes.push(json!({"protocol":"socks","tag":"return-hop",
            "settings":{"servers":[{"address":std::net::Ipv4Addr::LOCALHOST.to_string()}]}}));
        nodes.push(
            json!({"protocol":"vless","streamSettings":{"sockopt":{"dialerProxy":"return-hop"}}}),
        );
        let before = nodes[3..].to_vec();
        bind_xray_outbounds(&mut prepared.plan, "Wi-Fi");
        let nodes = prepared.plan.xray[0]["outbounds"].as_array().unwrap();
        assert_eq!(&nodes[3..], before);
        assert_eq!(nodes[0]["streamSettings"]["sockopt"]["interface"], "Wi-Fi");
    }

    #[test]
    fn primary_success_and_terminal_failures_never_retry() {
        for primary in [
            Ok(Ok(TestResult::default())),
            Ok(Err(TransferIssue::Error(Error::Network))),
            Ok(Err(TransferIssue::Error(Error::Timeout))),
            Ok(Err(TransferIssue::Error(Error::PermissionDenied))),
            Err(Error::InvalidUrl),
            Err(Error::Busy),
            Err(Error::Cancelled),
        ] {
            let result = download_with_retry(
                None,
                &AtomicBool::new(false),
                || Ok(TRANSFER_BUDGET),
                |provider, budget, io| {
                    assert_eq!(provider, DownloadProvider::CacheFly);
                    assert_eq!(budget, Duration::from_secs(6));
                    assert_eq!(io, Duration::from_millis(5800));
                    primary.clone()
                },
            );
            assert_eq!(
                result,
                primary.and_then(|r| r.map_err(TransferIssue::into_error))
            );
        }
    }

    #[test]
    fn download_deadline_reuses_unused_time_and_skips_short_attempts() {
        for (budgets, expected) in [
            ([12000, 6000, 2000], vec![6000, 4000, 2000]),
            ([12000, 11000, 9500], vec![6000, 4000, 9500]),
            ([12000, 6000, 749], vec![6000, 4000]),
        ] {
            let mut left = budgets.into_iter();
            let mut calls = Vec::new();
            let result = download_with_retry(
                None,
                &AtomicBool::new(false),
                || Ok(Duration::from_millis(left.next().unwrap())),
                |provider, budget, io| {
                    assert_eq!(provider, DownloadProvider::BUILTIN[calls.len()]);
                    assert_eq!(budget - io, COMPLETION_MARGIN);
                    calls.push(budget.as_millis());
                    match provider {
                        DownloadProvider::CacheFly => Err(Error::Timeout),
                        DownloadProvider::Cloudflare => {
                            Ok(Err(TransferIssue::RetryableDownload(Error::Network)))
                        }
                        _ => Ok(Ok(TestResult::default())),
                    }
                },
            );
            assert_eq!(calls, expected);
            assert_eq!(result.is_ok(), calls.len() == 3);
        }
    }

    #[test]
    fn custom_url_and_cancellation_prevent_provider_substitution() {
        let url = Secret("https://custom.example.test/".into());
        for custom in [Some(&url), None] {
            let cancel = AtomicBool::new(false);
            let result = download_with_retry(
                custom,
                &cancel,
                || Ok(TRANSFER_BUDGET),
                |provider, budget, _| {
                    if custom.is_some() {
                        assert_eq!(provider, DownloadProvider::Custom);
                        assert_eq!(budget, TRANSFER_BUDGET);
                    } else {
                        cancel.store(true, Ordering::Release);
                    }
                    Ok(Err(TransferIssue::RetryableDownload(Error::Network)))
                },
            );
            assert_eq!(
                result,
                Err(if custom.is_some() {
                    Error::Network
                } else {
                    Error::Cancelled
                })
            );
        }
    }

    #[test]
    fn slow_upload_retries_only_builtin_timeouts_with_margin() {
        let url = Secret("https://custom.example.test/".into());
        for (custom, error) in [
            (None, Error::Timeout),
            (Some(&url), Error::Timeout),
            (None, Error::Network),
            (None, Error::PermissionDenied),
            (None, Error::Cancelled),
        ] {
            let mut left = [12, 5].into_iter();
            let retry = custom.is_none() && error == Error::Timeout;
            let result = upload_with_retry(
                custom,
                &AtomicBool::new(false),
                || Ok(Duration::from_secs(left.next().unwrap())),
                |size, budget, io| {
                    assert_eq!(budget - io, COMPLETION_MARGIN);
                    if size == UploadSize::Normal {
                        assert_eq!(size.bytes(), 2097152);
                        assert_eq!(budget.as_secs(), if custom.is_some() { 12 } else { 7 });
                        Err(error)
                    } else {
                        assert!(retry);
                        assert_eq!(size.bytes(), 262144);
                        assert_eq!(budget.as_secs(), 5);
                        Ok(TestResult::default())
                    }
                },
            );
            assert_eq!(result.is_ok(), retry);
        }
    }

    #[test]
    fn speed_rates_and_partial_failure() {
        let mut sample = SpeedSample::default();
        let mut result = TestResult {
            elapsed_ms: 250,
            ..Default::default()
        };
        result.bytes.down = 1_000_000;
        result.bytes.up = 500_000;
        record_speed(&mut sample, TestKind::Download, Ok(result.clone()));
        record_speed(&mut sample, TestKind::Upload, Err(Error::Network));
        assert_eq!(sample.download_bps, Some(32_000_000));
        assert_eq!(sample.download_bytes, 1_000_000);
        assert_eq!(sample.upload_bps, None);
        assert_eq!(sample.error, Some(Error::Network));
        let mut second = SpeedSample::default();
        record_speed(
            &mut second,
            TestKind::Url,
            Ok(TestResult {
                latency_ms: Some(26),
                ..Default::default()
            }),
        );
        record_speed(&mut second, TestKind::Download, Err(Error::Timeout));
        record_speed(&mut second, TestKind::Upload, Ok(result));
        assert_eq!(second.latency_ms, Some(26));
        assert_eq!(second.error, Some(Error::Timeout));
        assert_eq!(second.download_bps, None);
        assert_eq!(second.upload_bps, Some(16_000_000));
        retain_error(&mut second, Error::PermissionDenied);
        assert_eq!(second.error, Some(Error::PermissionDenied));
        retain_error(&mut second, Error::Cancelled);
        retain_error(&mut second, Error::Network);
        assert_eq!(second.error, Some(Error::Cancelled));
        let mut startup = SpeedSample::default();
        retain_error(&mut startup, Error::EngineMissing);
        retain_error(&mut startup, Error::Timeout);
        assert_eq!(startup.error, Some(Error::EngineMissing));
    }

    #[test]
    fn speed_defaults_and_url_policy() {
        let db=SingleCatalog{group:Group::default(),profile:vaelis_config::from_value(json!({
            "type":"socks","tag":"Test","server":"speed.example.test","server_port":443,"version":"5"
        })).unwrap()};
        let settings = Settings::default();
        for (kind, expected) in [
            (TestKind::Download, vaelis_net::SPEED_DOWNLOAD),
            (TestKind::Upload, vaelis_net::SPEED_UPLOAD),
        ] {
            let plan = prepare_probe(&db, 1, kind, None, &settings).unwrap();
            let Target::ThroughProxy(_, url, _) = plan.target else {
                panic!()
            };
            assert_eq!(url.0, expected);
        }
        for url in [
            "http://speed.example.test",
            "https://speed.example.test/a b",
            "https://me@speed.example.test",
            "https://10.0.0.1",
        ] {
            assert!(matches!(
                prepare_probe(
                    &db,
                    1,
                    TestKind::Download,
                    Some(&Secret(url.into())),
                    &settings
                ),
                Err(Error::InvalidUrl)
            ));
        }
        assert!(matches!(
            prepare_probe(&db, 1, TestKind::ExitIp, None, &settings),
            Err(Error::InvalidUrl)
        ));
    }

    #[test]
    fn inactive_endpoint_uses_isolated_dns_under_fake_ip() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::{Ipv4Addr, TcpListener},
        };
        let mut settings = Settings::default();
        settings.dns.fake_ip = true;
        settings.dns.direct = "192.0.2.53".into();
        let db=SingleCatalog{group:Group::default(),profile:vaelis_config::from_value(json!({
            "type":"socks","tag":"Inactive","server":"inactive.example.test","server_port":443,"version":"5"
        })).unwrap()};
        let plan = prepare_probe(&db, 1, TestKind::Tcp, None, &settings).unwrap();
        let Target::Tcp(name, _, direct) = plan.target else {
            panic!("expected TCP")
        };
        let dns = vaelis_config::probe_dns(&direct, || Err(Error::Network)).unwrap();
        let config = resolver_plan(dns, "Ethernet 2").unwrap().plan.sing;
        assert_eq!(config["route"]["default_interface"], "Ethernet 2");
        assert_eq!(config["dns"]["final"], "dns-direct");
        assert_eq!(config["dns"]["servers"].as_array().unwrap().len(), 1);
        assert_eq!(config["dns"]["servers"][0]["server"], "192.0.2.53");
        assert!(config["dns"].get("rules").is_none());
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let control = vaelis_net::Control::new(
            listener.local_addr().unwrap().port(),
            Secret("x".repeat(32)),
        )
        .unwrap();
        let worker = std::thread::spawn(move || {
            for kind in ["A", "AAAA"] {
                let (mut socket, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(&socket);
                let mut request = String::new();
                reader.read_line(&mut request).unwrap();
                assert!(request.starts_with(&format!(
                    "GET /dns/query?name=inactive.example.test&type={kind} "
                )));
                let headers = reader
                    .lines()
                    .map_while(|line| line.ok())
                    .take_while(|s| !s.is_empty())
                    .collect::<Vec<_>>();
                assert!(
                    headers
                        .iter()
                        .any(|h| h.to_ascii_lowercase().starts_with("authorization: bearer "))
                );
                let response=json!({"Status":0,"Answer":[{"type":1,"data":"203.0.113.8"},{"type":5,"data":"alias.example.test."}]}).to_string();
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                    response.len(),
                    response
                )
                .unwrap();
            }
        });
        assert_eq!(
            control
                .probe_addresses(
                    &name,
                    &AtomicBool::new(false),
                    Instant::now() + Duration::from_secs(3)
                )
                .unwrap(),
            ["203.0.113.8".parse::<std::net::IpAddr>().unwrap()]
        );
        worker.join().unwrap();
    }

    #[test]
    fn prepare_probe_preserves_global_tls_defaults() {
        let profile = vaelis_config::from_value(serde_json::json!({
            "type": "vless",
            "tag": "ProbeTls",
            "server": "203.0.113.10",
            "server_port": 443,
            "uuid": "11111111-1111-4111-8111-111111111111",
            "tls": { "enabled": true, "server_name": "probe.example.test" }
        }))
        .unwrap();
        let db = SingleCatalog {
            group: Group {
                name: "Default".into(),
                ..Group::default()
            },
            profile,
        };
        let mut settings = Settings::default();
        settings.tls.fingerprint = Some("firefox".into());
        settings.tls.fragment = true;
        let plan = prepare_probe(&db, 1, TestKind::Url, None, &settings).unwrap();
        let Target::ThroughProxy(mut prepared, _, _) = plan.target else {
            panic!("expected proxy target")
        };
        assert_eq!(prepared.plan.sing["route"]["auto_detect_interface"], true);
        prepared.plan.xray.push(serde_json::json!({"outbounds":[{"protocol":"vless"},{"protocol":"socks","tag":"return-proxy","settings":{"servers":[{"address":"127.0.0.1"}]}}]}));
        bind_config(&mut prepared.plan, "Ethernet 2");
        let route = &prepared.plan.sing["route"];
        assert!(route.get("auto_detect_interface").is_none());
        assert_eq!(route["default_interface"], "Ethernet 2");
        assert_eq!(route["default_domain_resolver"], "dns-direct");
        let nodes = &prepared.plan.xray[0]["outbounds"];
        assert_eq!(
            nodes[0]["streamSettings"]["sockopt"]["interface"],
            "Ethernet 2"
        );
        assert!(nodes[1].get("streamSettings").is_none());
        let outbounds = prepared.plan.sing["outbounds"].as_array().unwrap();
        let proxy = outbounds.iter().find(|o| o["tag"] == "proxy").unwrap();
        assert_eq!(proxy["tls"]["utls"]["fingerprint"], "firefox");
        assert_eq!(proxy["tls"]["fragment"], true);
    }

    #[test]
    fn cold_start_and_dns_share_one_deadline() {
        let cancel = AtomicBool::new(false);
        let now = Instant::now();
        let budget = Duration::from_millis(250);
        let deadline = now + budget;
        let after_setup = now + Duration::from_millis(200);
        let capped = crate::startup_deadline(after_setup, Some(deadline));
        assert_eq!(
            capped.duration_since(after_setup),
            Duration::from_millis(50)
        );
        assert_eq!(
            crate::startup_deadline(now, Some(now + Duration::from_secs(60))),
            now + Duration::from_secs(15)
        );
        let expired = crate::startup_deadline(now, Some(now));
        let control = vaelis_net::Control::new(1, Secret("x".repeat(32))).unwrap();
        assert_eq!(
            control.probe_addresses("inactive.example.test", &cancel, expired),
            Err(Error::Timeout)
        );
        assert_eq!(remaining(now, &cancel), Err(Error::Timeout));
        cancel.store(true, Ordering::Release);
        assert_eq!(remaining(deadline, &cancel), Err(Error::Cancelled));
    }

    #[test]
    fn blocking_operation_cannot_hold_shutdown_open() {
        let stop = Arc::new(AtomicBool::new(false));
        let signal = stop.clone();
        let (release, rx) = mpsc::channel();
        let (done, wait) = mpsc::channel();
        let result = interruptible(&stop, Duration::from_secs(3), move |flag| {
            signal.store(true, Ordering::Release);
            rx.recv_timeout(Duration::from_secs(3)).unwrap();
            done.send(flag.load(Ordering::Acquire)).unwrap();
            Ok(())
        });
        assert_eq!(result, Err(Error::Cancelled));
        release.send(()).unwrap();
        assert!(wait.recv_timeout(Duration::from_secs(1)).unwrap());
    }
}
