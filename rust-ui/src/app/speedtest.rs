//! Presentation state for one comparison. The caller owns job IDs and cancellation.
use super::*;
use crate::{design::icons::Icon, server_label::ServerLabel};

const SHORT_SAMPLE_BYTES: u64 = 1_048_576;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Direct,
    Vpn,
}

#[derive(Default, Clone)]
pub struct Sample {
    /// Decimal bits per second. Missing measurements are distinct from zero.
    pub download_bps: Option<u64>,
    pub download_bytes: u64,
    pub upload_bytes: u64,
    pub upload_bps: Option<u64>,
    pub latency_ms: Option<u32>,
    pub error: Option<Issue>,
}

pub enum Intent {
    Start(Option<dto::Secret>),
    Cancel,
}

#[derive(Default)]
pub struct Comparison {
    pub direct: Sample,
    pub vpn: Sample,
    pub running: Option<Phase>,
    pub(super) visible: bool,
    pub(super) scroll_requested: bool,
    url: String,
    cancel_pending: bool,
    vpn_only: bool,
}

pub(super) fn speed(bps: Option<u64>, l: Lang) -> String {
    bps.map_or_else(
        || "—".into(),
        |v| format!("{:.1} {}", v as f64 / 1_000_000., l.t("Мбит/с", "Mbps")),
    )
}

fn is_short_sample(sample: &Sample) -> bool {
    sample.download_bps.is_some()
        && sample.download_bytes > 0
        && sample.download_bytes <= SHORT_SAMPLE_BYTES
}

fn fraction(value: Option<u64>, peer: Option<u64>) -> f32 {
    let v = value.unwrap_or_default();
    v as f32 / v.max(peer.unwrap_or_default()).max(1) as f32
}

pub(super) fn summary(direct: &Sample, vpn: &Sample, l: Lang) -> String {
    // IPC v1 cannot establish that both downloads used the same provider.
    match (direct.latency_ms, vpn.latency_ms) {
        (Some(a), Some(b)) => format!("{:+} {}", i64::from(b) - i64::from(a), l.t("мс", "ms")),
        _ => String::new(),
    }
}

pub(super) fn sample_error_text(sample: &Sample, error: Issue, l: Lang) -> String {
    let mut missing = Vec::new();
    if sample.download_bps.is_none() {
        missing.push(l.t("Скачивание", "Download"));
    }
    if sample.upload_bps.is_none() {
        missing.push(l.t("Отдача", "Upload"));
    }
    if sample.latency_ms.is_none() {
        missing.push(l.t("Пинг", "Ping"));
    }
    if error == Issue::OperationTimeout {
        return match missing.as_slice() {
            [metric] => format!(
                "{metric} · {}",
                l.t(
                    "Сервер измерения не ответил вовремя.",
                    "The test server did not respond in time.",
                )
            ),
            _ => l
                .t(
                    "Не удалось завершить измерение вовремя.",
                    "Could not finish measurement in time.",
                )
                .to_owned(),
        };
    }
    match missing.as_slice() {
        [metric] => format!("{metric} · {}", l.error(error)),
        [] => l.error(error).to_owned(),
        _ if matches!(
            error,
            Issue::Cancelled | Issue::EngineMissing | Issue::EngineStopped | Issue::Permission
        ) =>
        {
            l.error(error).to_owned()
        }
        _ => l
            .t(
                "Часть измерений недоступна.",
                "Some measurements are unavailable.",
            )
            .to_owned(),
    }
}

fn metrics(ui: &mut Ui, l: Lang, sample: &Sample, peer: &Sample, color: Color32) {
    let p = Palette::get(ui);
    let rt = ThemeRuntime::get(ui.ctx());
    let ping = sample.latency_ms.map(u64::from);
    let short_download = is_short_sample(sample);
    let short_upload =
        sample.upload_bps.is_some() && (1..=SHORT_SAMPLE_BYTES).contains(&sample.upload_bytes);
    for (i, (label, value, other)) in [
        (
            l.t("Скачивание", "Download"),
            sample.download_bps,
            peer.download_bps,
        ),
        (l.t("Отдача", "Upload"), sample.upload_bps, peer.upload_bps),
        (l.t("Пинг", "Ping"), ping, peer.latency_ms.map(u64::from)),
    ]
    .into_iter()
    .enumerate()
    {
        let text = if i == 2 {
            value.map_or_else(|| "—".into(), |ms| format!("{ms} {}", l.t("мс", "ms")))
        } else {
            speed(value, l)
        };
        ui.add_space(12.);
        if (i == 0 && short_download) || (i == 1 && short_upload) {
            ui.horizontal_wrapped(|ui| {
                c::caption(ui, label);
                c::caption(ui, format!("· {}", l.t("Короткий замер", "Short sample")));
            });
        } else {
            c::caption(ui, label);
        }
        ui.label(
            RichText::new(text)
                .font(medium(19. * rt.scale))
                .color(if value.is_some() { p.text } else { p.subtle }),
        );
        let fill = ui.ctx().animate_value_with_time(
            ui.id().with(("metric", i)),
            fraction(value, other),
            0.32,
        );
        let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.), Sense::hover());
        ui.painter().rect_filled(track, 3., p.outline);
        if fill > 0. {
            let mut bar = track;
            bar.set_width(track.width() * fill);
            ui.painter().rect_filled(bar, 3., color);
        }
    }
    if let Some(error) = sample.error {
        ui.add_space(10.);
        egui::Frame::new()
            .fill(p.error.linear_multiply(0.10))
            .stroke(Stroke::new(1_f32, p.error.linear_multiply(0.35)))
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(sample_error_text(sample, error, l))
                        .size(rt.caption_size)
                        .color(p.error),
                );
            });
    }
}

impl Comparison {
    pub fn begin(&mut self) {
        self.cancel_pending = false;
        self.direct = Sample::default();
        self.vpn = Sample::default();
        self.running = Some(Phase::Direct);
    }

    /// Accept a completed leg. Keep partial results visible on cancellation or failure.
    pub fn record(&mut self, phase: Phase, sample: Sample) {
        match phase {
            Phase::Direct => {
                self.direct = sample;
                self.running = Some(Phase::Vpn);
            }
            Phase::Vpn => {
                self.vpn = sample;
                self.running = None;
            }
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        l: Lang,
        server: &ServerLabel,
        high_contrast: bool,
        can_rerun: bool,
    ) -> Option<Intent> {
        let p = Palette::get(ui);
        let rt = ThemeRuntime::get(ui.ctx());
        let two_cols_min = (520. * rt.scale.max(1.)).max(520.);
        let cards = |index: usize, ui: &mut Ui| {
            let direct = index == 0;
            let (sample, peer, color, title) = if direct {
                (
                    &self.direct,
                    &self.vpn,
                    p.positive,
                    l.t("Без VPN", "Without VPN"),
                )
            } else {
                (&self.vpn, &self.direct, p.tint, l.t("С VPN", "With VPN"))
            };
            ui.push_id(index, |ui| {
                c::surface_with_margin(ui, Margin::same(16), |ui| {
                    ui.spacing_mut().item_spacing = vec2(rt.item_gap[0], rt.item_gap[1]);
                    ui.label(
                        RichText::new(title)
                            .color(color)
                            .font(medium(rt.label_size)),
                    );
                    ui.allocate_ui_with_layout(
                        vec2(
                            ui.available_width(),
                            if high_contrast {
                                rt.server_height(true)
                            } else {
                                rt.control
                            },
                        ),
                        Layout::top_down(Align::Min),
                        |ui| {
                            if direct {
                                c::line(ui, rt.control, |ui| {
                                    c::glyph(ui, Icon::Proxy, 18., p.subtle);
                                    c::caption(ui, l.t("Напрямую", "Direct connection"));
                                });
                            } else {
                                c::server_identity(ui, p.panel, server, l, None, high_contrast);
                            }
                        },
                    );
                    metrics(ui, l, sample, peer, color);
                })
            });
        };
        if self.vpn_only {
            cards(1, ui);
        } else if ui.available_width() >= two_cols_min {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 20.;
                ui.columns(2, |cols| {
                    for (index, col) in cols.iter_mut().enumerate() {
                        cards(index, col);
                    }
                });
            });
        } else {
            cards(0, ui);
            ui.add_space(12.);
            cards(1, ui);
        }
        ui.add_space(16.);
        let badge = summary(&self.direct, &self.vpn, l);
        if !badge.is_empty() {
            egui::Frame::new()
                .fill(p.selected)
                .corner_radius(8)
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.label(RichText::new(badge).color(p.tint).strong());
                });
            ui.add_space(12.);
        }
        if let Some(phase) = self.running {
            let cancel = ui
                .horizontal_wrapped(|ui| {
                    ui.spinner();
                    ui.label(match phase {
                        Phase::Direct => l.t("Измерение без VPN…", "Testing without VPN…"),
                        Phase::Vpn => l.t("Измерение через VPN…", "Testing through VPN…"),
                    });
                    c::plain(ui, l.cancel(), None).clicked()
                })
                .inner;
            return cancel.then_some(Intent::Cancel);
        }
        let kind = dto::TestKind::Download;
        ui.collapsing(test_input::custom_label(l), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.url)
                    .password(true)
                    .hint_text("https://…")
                    .desired_width(f32::INFINITY),
            );
            if let Some(hint) = test_input::endpoint_hint(kind, l) {
                c::caption(ui, hint);
            }
        });
        let url = test_input::validate_url(kind, Some(&self.url), l);
        if let Err(message) = &url {
            ui.colored_label(p.error, *message);
        }
        ui.add_space(8.);
        if ui
            .add_enabled_ui(can_rerun && url.is_ok(), |ui| {
                c::primary(
                    ui,
                    l.t("Запустить заново", "Run again"),
                    Some(Icon::SpeedGauge),
                )
            })
            .inner
            .clicked()
        {
            return url.ok().map(Intent::Start);
        }
        None
    }
}

impl From<&dto::SpeedSample> for Sample {
    fn from(sample: &dto::SpeedSample) -> Self {
        Self {
            download_bps: sample.download_bps,
            download_bytes: sample.download_bytes,
            upload_bps: sample.upload_bps,
            upload_bytes: sample.upload_bytes,
            latency_ms: sample.latency_ms,
            error: sample.error.map(Issue::from_operation),
        }
    }
}

impl Comparison {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
}

impl App {
    pub(super) fn start_speedtest(&mut self, profile_id: Id, include_direct: bool) {
        self.speed_ui.visible = true;
        self.speed_ui.scroll_requested = true;
        if self.store.speed.running {
            return;
        }
        if !self
            .store
            .profile(profile_id)
            .is_some_and(|p| !self.store.is_archived(p))
        {
            return;
        }
        self.speed_ui.url.clear();
        self.queue_comparison(profile_id, include_direct, None);
    }

    fn queue_comparison(&mut self, profile_id: Id, include_direct: bool, url: Option<dto::Secret>) {
        self.speed_ui.visible = true;
        self.speed_ui.begin();
        self.speed_ui.vpn_only = !include_direct;
        self.store.queue(
            Op::SpeedCompare {
                profile_id,
                include_direct,
                url,
            },
            Purpose::SpeedCompare,
        );
    }

    pub(super) fn send_speed_cancel(&mut self) {
        if !self.store.speed.running {
            self.speed_ui.cancel_pending = false;
        } else if self.speed_ui.cancel_pending
            && let Some(job_id) = self.store.speed.job
        {
            self.store.queue(Op::Cancel { job_id }, Purpose::Cancel);
            self.speed_ui.cancel_pending = false;
        }
    }

    pub(super) fn speedtest_card(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        let outer_pad = if ui.available_height() < 577. { 16 } else { 20 };
        let id = self
            .store
            .speed
            .profile_id
            .or_else(|| self.store.link.current());
        let (dismiss, intent) = c::surface_with_margin(ui, Margin::same(outer_pad), |ui| {
            let header = ui.scope(|ui| dialog_header(ui, l, l.t("Спидтест", "Speed test")));
            if self.speed_ui.scroll_requested {
                header.response.scroll_to_me(Some(egui::Align::TOP));
                self.speed_ui.scroll_requested = false;
            }
            if header.inner {
                return (true, None);
            }
            ui.add_space(12.);
            let Some(id) = id else {
                c::secondary(ui, l.t("Профиль не выбран", "No profile selected"));
                return (false, None);
            };
            let Some(profile) = self.store.profile(id) else {
                c::secondary(ui, l.t("Профиль удалён", "Profile deleted"));
                if self.store.speed.running && c::plain(ui, l.cancel(), None).clicked() {
                    return (false, Some((id, Intent::Cancel)));
                }
                return (false, None);
            };
            let archived = self.store.is_archived(profile);
            let label = profile.label(l);
            let state = &self.store.speed;
            self.speed_ui.vpn_only = !state.include_direct;
            if let Some(sample) = &state.direct {
                self.speed_ui.record(Phase::Direct, sample.into());
            }
            if let Some(sample) = &state.vpn {
                self.speed_ui.record(Phase::Vpn, sample.into());
            }
            self.speed_ui.running =
                state
                    .running
                    .then_some(if state.include_direct && state.direct.is_none() {
                        Phase::Direct
                    } else {
                        Phase::Vpn
                    });
            if archived {
                c::caption(
                    ui,
                    l.t(
                        "Группа в архиве — повторный запуск недоступен.",
                        "Group is archived — rerun is unavailable.",
                    ),
                );
            }
            if let Some(error) = state.error {
                ui.colored_label(Palette::get(ui).error, l.error(error));
            }
            let ready = self.store.link.ready();
            let intent = self.speed_ui.show(
                ui,
                l,
                &label,
                c::server_high_contrast(&self.prefs.theme_preset),
                ready && !archived,
            );
            (false, intent.map(|value| (id, value)))
        });
        if dismiss {
            self.speed_ui.visible = false;
        }
        match intent {
            Some((id, Intent::Start(url)))
                if self
                    .store
                    .profile(id)
                    .is_some_and(|p| !self.store.is_archived(p)) =>
            {
                self.queue_comparison(id, self.store.speed.include_direct, url)
            }
            Some((_, Intent::Cancel)) => self.speed_ui.cancel_pending = true,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phase_errors_do_not_blame_unrelated_metrics() {
        let mut sample = Sample::default();
        for error in [Issue::EngineMissing, Issue::EngineStopped, Issue::Cancelled] {
            assert_eq!(
                sample_error_text(&sample, error, Lang::En),
                Lang::En.error(error)
            );
        }
        let aggregate = sample_error_text(&sample, Issue::Network, Lang::En);
        assert!(!aggregate.contains("Download") && !aggregate.contains("Upload"));
        sample.download_bps = Some(1);
        sample.latency_ms = Some(90);
        assert!(sample_error_text(&sample, Issue::Network, Lang::En).starts_with("Upload"));
    }
    #[test]
    fn rates_and_bars_share_a_scale() {
        assert_eq!(speed(Some(142_500_000), Lang::Ru), "142.5 Мбит/с");
        assert_eq!(speed(Some(0), Lang::En), "0.0 Mbps");
        assert_eq!(speed(None, Lang::Ru), "—");
        assert_eq!(fraction(None, Some(0)), 0.);
        assert_eq!(fraction(Some(2), Some(8)), 0.25);
        assert_eq!(fraction(Some(8), Some(2)), 1.);
    }
    #[test]
    fn partial_measurements_survive_and_do_not_divide_by_zero() {
        let mut view = Comparison::default();
        view.begin();
        view.record(
            Phase::Direct,
            Sample {
                download_bps: Some(100),
                download_bytes: 2_000_000,
                latency_ms: Some(9),
                ..Default::default()
            },
        );
        assert!(view.running == Some(Phase::Vpn));
        view.record(
            Phase::Vpn,
            Sample {
                download_bps: Some(78),
                download_bytes: 2_000_000,
                latency_ms: Some(41),
                error: Some(Issue::OperationTimeout),
                ..Default::default()
            },
        );
        assert_eq!(summary(&view.direct, &view.vpn, Lang::Ru), "+32 мс");
        view.vpn.download_bps = Some(0);
        assert_eq!(summary(&view.vpn, &view.direct, Lang::En), "-32 ms");
        assert!(view.running.is_none());
    }
}
