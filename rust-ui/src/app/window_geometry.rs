use super::{App, Context, Duration, Instant, egui};
use crate::preferences::WindowGeometry;

const DEBOUNCE: Duration = Duration::from_millis(600);
const SETTLE: Duration = Duration::from_millis(200);

pub(super) struct Tracker {
    saved: WindowGeometry,
    save_at: Option<Instant>,
    settle_until: Instant,
}

impl Tracker {
    pub(super) fn new(saved: WindowGeometry, now: Instant) -> Self {
        Self {
            saved,
            save_at: None,
            settle_until: now + SETTLE,
        }
    }

    pub(super) fn saved(&mut self, geometry: WindowGeometry) {
        self.saved = geometry;
        self.save_at = None;
    }

    pub(super) fn reopen(&mut self, maximized: Option<bool>, now: Instant) -> bool {
        self.settle_until = now + SETTLE;
        self.saved.maximized && maximized == Some(false)
    }

    fn observe(&mut self, current: &mut WindowGeometry, next: WindowGeometry, now: Instant) {
        // Native restore can briefly report a normal rectangle before maximization.
        if (!next.maximized && now < self.settle_until) || *current == next {
            return;
        }
        *current = next;
        self.save_at = (next != self.saved).then_some(now + DEBOUNCE);
    }
}

fn observation(
    current: WindowGeometry,
    viewport: egui::ViewportId,
    info: &egui::ViewportInfo,
    hidden: bool,
    zoom: f32,
) -> Option<WindowGeometry> {
    if hidden || viewport != egui::ViewportId::ROOT || info.minimized? || info.fullscreen? {
        return None;
    }
    let size = info.inner_rect?.size() * zoom;
    if !size.is_finite() || size.x < 1.0 || size.y < 1.0 {
        return None;
    }
    let mut next = WindowGeometry {
        maximized: info.maximized?,
        ..current
    };
    if !next.maximized {
        next.inner_size = Some([size.x.round() as u32, size.y.round() as u32]);
        next.sanitize();
    }
    Some(next)
}

impl App {
    pub(super) fn track_window(&mut self, ctx: &Context) {
        let Some(tracker) = &mut self.geometry else {
            return;
        };
        let now = Instant::now();
        let zoom = ctx.zoom_factor();
        let next = ctx.input(|i| {
            observation(
                self.prefs.window,
                i.raw.viewport_id,
                i.viewport(),
                self.hidden.get(),
                zoom,
            )
        });
        if let Some(next) = next {
            tracker.observe(&mut self.prefs.window, next, now);
            if now < tracker.settle_until && next != self.prefs.window {
                ctx.request_repaint_after(tracker.settle_until - now);
            }
        }
        if let Some(deadline) = tracker.save_at {
            if now >= deadline {
                self.flush_window();
            } else {
                ctx.request_repaint_after(deadline - now);
            }
        }
    }

    pub(super) fn flush_window(&mut self) {
        if !self.hidden.get()
            && let Some(tracker) = &mut self.geometry
            && tracker.save_at.take().is_some()
        {
            self.persist();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Rect, ViewportId, ViewportInfo, vec2};

    fn normal() -> ViewportInfo {
        ViewportInfo {
            inner_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 600.))),
            minimized: Some(false),
            maximized: Some(false),
            fullscreen: Some(false),
            ..Default::default()
        }
    }

    #[test]
    fn ignores_hidden_popup_minimized_fullscreen_and_invalid_rectangles() {
        let g = WindowGeometry::default();
        assert!(observation(g, ViewportId::ROOT, &normal(), true, 1.).is_none());
        assert!(observation(g, ViewportId::from_hash_of("popup"), &normal(), false, 1.).is_none());
        for info in [
            ViewportInfo {
                minimized: Some(true),
                ..normal()
            },
            ViewportInfo {
                fullscreen: Some(true),
                ..normal()
            },
            ViewportInfo {
                maximized: None,
                ..normal()
            },
            ViewportInfo {
                inner_rect: None,
                ..normal()
            },
            ViewportInfo {
                inner_rect: Some(Rect::ZERO),
                ..normal()
            },
        ] {
            assert!(observation(g, ViewportId::ROOT, &info, false, 1.).is_none());
        }
        assert!(observation(g, ViewportId::ROOT, &normal(), false, f32::NAN).is_none());
    }

    #[test]
    fn zoom_and_maximize_preserve_normal_logical_size() {
        let mut g = WindowGeometry::default();
        g = observation(g, ViewportId::ROOT, &normal(), false, 1.3).unwrap();
        assert_eq!(g.inner_size, Some([1300, 780]));
        let maximized = ViewportInfo {
            maximized: Some(true),
            ..normal()
        };
        g = observation(g, ViewportId::ROOT, &maximized, false, 1.).unwrap();
        assert!(g.maximized);
        assert_eq!(g.inner_size, Some([1300, 780]));
        g = observation(g, ViewportId::ROOT, &normal(), false, 1.).unwrap();
        assert!(!g.maximized);
        assert_eq!(g.inner_size, Some([1000, 600]));
    }

    #[test]
    fn startup_and_tray_restore_ignore_transient_normal_frames() {
        let mut g = WindowGeometry {
            inner_size: Some([1234, 800]),
            maximized: true,
        };
        let start = Instant::now();
        let mut tracker = Tracker::new(g, start);
        let restored = observation(g, ViewportId::ROOT, &normal(), false, 1.).unwrap();
        tracker.observe(&mut g, restored, start);
        assert_eq!(g, tracker.saved);
        let show = start + Duration::from_secs(30);
        assert!(!tracker.reopen(Some(true), show));
        assert!(tracker.reopen(Some(false), show));
        tracker.observe(&mut g, restored, show);
        assert_eq!(g, tracker.saved);
        assert!(tracker.save_at.is_none());
        tracker.observe(&mut g, restored, show + SETTLE);
        assert_eq!(g, restored);
        tracker.saved(g);
        assert!(!tracker.reopen(Some(false), show + Duration::from_secs(1)));
    }

    #[test]
    fn debounce_resets_on_resize_and_cancels_on_revert_or_save() {
        let mut g = WindowGeometry::default();
        let start = Instant::now();
        let mut tracker = Tracker::new(g, start);
        let now = start + SETTLE;
        let a = observation(g, ViewportId::ROOT, &normal(), false, 1.).unwrap();
        let b = observation(g, ViewportId::ROOT, &normal(), false, 1.1).unwrap();
        tracker.observe(&mut g, a, now);
        tracker.observe(&mut g, a, now + DEBOUNCE / 2);
        assert_eq!(tracker.save_at, Some(now + DEBOUNCE));
        tracker.observe(&mut g, b, now + DEBOUNCE / 2);
        assert_eq!(tracker.save_at, Some(now + DEBOUNCE + DEBOUNCE / 2));
        tracker.observe(&mut g, tracker.saved, now + DEBOUNCE);
        assert!(tracker.save_at.is_none());
        tracker.observe(&mut g, a, now + DEBOUNCE);
        tracker.saved(g);
        assert!(tracker.save_at.is_none());
    }
}
