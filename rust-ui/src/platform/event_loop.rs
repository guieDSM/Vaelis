//! Win32 suppresses WM_PAINT for hidden windows. eframe 0.33 can replace
//! ControlFlow::Poll with Wait/WaitUntil before about_to_wait, and egui
//! coalesces repeated zero-delay repaint requests. Track root redraw demand
//! explicitly via a latch and EventLoopProxy wakeups while our single window
//! is hidden. Idle hidden windows stay in Wait with zero polling.
use super::RootWake;
use eframe::{EframeWinitApplication, UserEvent};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::WindowId,
};

pub(crate) fn run(
    options: eframe::NativeOptions,
    hidden: Rc<Cell<bool>>,
    make_app: impl FnOnce(&eframe::CreationContext<'_>, RootWake) -> Box<dyn eframe::App>,
) -> eframe::Result {
    let events = EventLoop::<UserEvent>::with_user_event().build()?;
    let proxy = events.create_proxy();
    let external_wake = Arc::new(AtomicBool::new(false));
    let wake_flag = external_wake.clone();
    let create: eframe::AppCreator<'_> = Box::new(move |cc| {
        let wake = RootWake::with_proxy(&cc.egui_ctx, proxy, wake_flag);
        Ok(make_app(cc, wake))
    });
    let mut desktop = Desktop {
        app: eframe::create_native("Vaelis", options, create, &events),
        hidden,
        external_wake,
        wake_state: HiddenWake::default(),
    };
    events.run_app(&mut desktop)?;
    Ok(())
}

/// Platform-independent state machine guarding hidden-root redraw delivery.
pub(crate) struct HiddenWake<Id: Copy + Eq> {
    root_window: Option<Id>,
    root_redraw_pending: bool,
    scheduled_deadline: Option<Instant>,
}

impl<Id: Copy + Eq> Default for HiddenWake<Id> {
    fn default() -> Self {
        Self {
            root_window: None,
            root_redraw_pending: false,
            scheduled_deadline: None,
        }
    }
}

impl<Id: Copy + Eq> HiddenWake<Id> {
    pub(crate) fn on_window_event_start(&mut self, id: Id, is_redraw: bool) {
        if is_redraw && self.root_window == Some(id) {
            self.root_redraw_pending = false;
        }
    }

    pub(crate) fn on_window_event_end(
        &mut self,
        id: Id,
        was_hidden: bool,
        now_hidden: bool,
        control_flow_poll: bool,
    ) {
        // Confirm the root window on the visible -> hidden transition, which
        // only the root App::frame() triggers. Never replace it on popup events.
        if (!was_hidden && now_hidden) || (self.root_window.is_none() && !now_hidden) {
            self.root_window = Some(id);
        }
        if now_hidden && control_flow_poll {
            self.root_redraw_pending = true;
        }
    }

    pub(crate) fn on_root_repaint_event(&mut self, when: Instant, now: Instant) {
        if when <= now {
            self.root_redraw_pending = true;
        } else {
            self.scheduled_deadline =
                Some(self.scheduled_deadline.map_or(when, |old| old.min(when)));
        }
    }

    pub(crate) fn on_new_events(
        &mut self,
        hidden: bool,
        resume_time_reached: bool,
        now: Instant,
        control_flow_poll: bool,
    ) {
        if hidden {
            let due = self.scheduled_deadline.is_some_and(|d| d <= now);
            if due {
                self.scheduled_deadline = None;
            }
            if resume_time_reached || due || control_flow_poll {
                self.root_redraw_pending = true;
            }
        }
    }

    pub(crate) fn on_control_flow(&mut self, hidden: bool, control_flow_poll: bool) {
        if hidden && control_flow_poll {
            self.root_redraw_pending = true;
        }
    }

    pub(crate) fn note_external_wake(&mut self, external_pending: bool) {
        if external_pending {
            self.root_redraw_pending = true;
        }
    }

    pub(crate) fn take_synthetic_redraw(
        &mut self,
        hidden: bool,
        exiting: bool,
        now: Instant,
    ) -> Option<Id> {
        if !hidden || exiting {
            return None;
        }
        if self.scheduled_deadline.is_some_and(|d| d <= now) {
            self.scheduled_deadline = None;
            self.root_redraw_pending = true;
        }
        if self.root_redraw_pending
            && let Some(id) = self.root_window
        {
            self.root_redraw_pending = false;
            return Some(id);
        }
        None
    }

    pub(crate) fn needs_poll(&self, hidden: bool, exiting: bool) -> bool {
        hidden && !exiting && self.root_redraw_pending && self.root_window.is_some()
    }
}

struct Desktop<'a> {
    app: EframeWinitApplication<'a>,
    hidden: Rc<Cell<bool>>,
    external_wake: Arc<AtomicBool>,
    wake_state: HiddenWake<WindowId>,
}

impl Desktop<'_> {
    fn sync_wake(&mut self, events: &ActiveEventLoop) {
        self.wake_state.on_control_flow(
            self.hidden.get(),
            events.control_flow() == ControlFlow::Poll,
        );
        self.wake_state
            .note_external_wake(self.external_wake.swap(false, Ordering::AcqRel));
    }
}

impl ApplicationHandler<UserEvent> for Desktop<'_> {
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let now = Instant::now();
        self.sync_wake(events);
        if let Some(id) =
            self.wake_state
                .take_synthetic_redraw(self.hidden.get(), events.exiting(), now)
        {
            self.app
                .window_event(events, id, WindowEvent::RedrawRequested);
            self.sync_wake(events);
        }
        self.app.about_to_wait(events);
        self.sync_wake(events);
        if self
            .wake_state
            .needs_poll(self.hidden.get(), events.exiting())
        {
            events.set_control_flow(ControlFlow::Poll);
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let was_hidden = self.hidden.get();
        let is_redraw = matches!(event, WindowEvent::RedrawRequested);
        self.wake_state.on_window_event_start(id, is_redraw);
        self.app.window_event(events, id, event);
        self.wake_state.on_window_event_end(
            id,
            was_hidden,
            self.hidden.get(),
            events.control_flow() == ControlFlow::Poll,
        );
    }
    fn new_events(&mut self, events: &ActiveEventLoop, cause: StartCause) {
        let now = Instant::now();
        let resume = matches!(cause, StartCause::ResumeTimeReached { .. });
        self.app.new_events(events, cause);
        self.wake_state.on_new_events(
            self.hidden.get(),
            resume,
            now,
            events.control_flow() == ControlFlow::Poll,
        );
    }
    fn user_event(&mut self, events: &ActiveEventLoop, event: UserEvent) {
        if let UserEvent::RequestRepaint {
            viewport_id, when, ..
        } = &event
            && *viewport_id == eframe::egui::ViewportId::ROOT
        {
            self.wake_state.on_root_repaint_event(*when, Instant::now());
        }
        self.app.user_event(events, event);
        self.sync_wake(events);
    }
    fn device_event(&mut self, events: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.app.device_event(events, id, event);
    }
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.app.resumed(events);
    }
    fn suspended(&mut self, events: &ActiveEventLoop) {
        self.app.suspended(events);
    }
    fn memory_warning(&mut self, events: &ActiveEventLoop) {
        self.app.memory_warning(events);
    }
    fn exiting(&mut self, events: &ActiveEventLoop) {
        self.app.exiting(events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn hidden_redraw_survives_poll_to_wait() {
        let now = Instant::now();
        let mut wake = HiddenWake::default();
        wake.on_window_event_end(1_u32, false, true, false);
        wake.on_control_flow(true, true);
        // Simulate eframe replacing Poll with Wait before about_to_wait.
        wake.on_control_flow(true, false);
        assert_eq!(wake.take_synthetic_redraw(true, false, now), Some(1));
        assert_eq!(wake.take_synthetic_redraw(true, false, now), None);
        assert!(!wake.needs_poll(true, false));
    }

    #[test]
    fn hidden_redraw_survives_wait_until() {
        let now = Instant::now();
        let mut wake = HiddenWake::default();
        wake.on_window_event_end(1_u32, false, true, false);
        wake.on_root_repaint_event(now, now);
        wake.on_root_repaint_event(now + Duration::from_secs(5), now);
        wake.on_control_flow(true, false);
        assert_eq!(wake.take_synthetic_redraw(true, false, now), Some(1));
        assert_eq!(wake.take_synthetic_redraw(true, false, now), None);
        assert_eq!(
            wake.take_synthetic_redraw(true, false, now + Duration::from_secs(5)),
            Some(1)
        );
    }

    #[test]
    fn popup_cannot_replace_root_window_id() {
        let now = Instant::now();
        let mut wake = HiddenWake::default();
        wake.on_window_event_end(10_u32, false, false, false);
        wake.on_window_event_end(20_u32, false, false, false);
        wake.on_window_event_end(10_u32, false, true, false);
        wake.on_window_event_end(20_u32, true, true, false);
        wake.note_external_wake(true);
        assert_eq!(wake.take_synthetic_redraw(true, false, now), Some(10));
    }

    #[test]
    fn external_wake_arms_redraw_even_when_hidden_and_idle() {
        let now = Instant::now();
        let mut wake = HiddenWake::default();
        wake.on_window_event_end(1_u32, false, true, false);
        assert!(!wake.needs_poll(true, false));
        wake.note_external_wake(true);
        assert!(wake.needs_poll(true, false));
        assert_eq!(wake.take_synthetic_redraw(true, false, now), Some(1));
        wake.on_new_events(true, true, now, false);
        assert_eq!(wake.take_synthetic_redraw(true, false, now), Some(1));
    }
}
