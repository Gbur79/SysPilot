use slint::ComponentHandle;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use syspilot_gui::{AppWindow, report_ui_action_error};

thread_local! {
    static HEADLESS_WINDOW: RefCell<
        Option<Rc<slint::platform::software_renderer::MinimalSoftwareWindow>>,
    > = const { RefCell::new(None) };
}

struct TestEventLoopProxy {
    tx: mpsc::Sender<Box<dyn FnOnce() + Send>>,
}

impl slint::platform::EventLoopProxy for TestEventLoopProxy {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
        Ok(())
    }

    fn invoke_from_event_loop(
        &self,
        event: Box<dyn FnOnce() + Send>,
    ) -> Result<(), slint::EventLoopError> {
        self.tx
            .send(event)
            .map_err(|_| slint::EventLoopError::EventLoopTerminated)
    }
}

struct HeadlessEventLoopPlatform {
    start: Instant,
    tx: mpsc::Sender<Box<dyn FnOnce() + Send>>,
}

impl slint::platform::Platform for HeadlessEventLoopPlatform {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        let window =
            slint::platform::software_renderer::MinimalSoftwareWindow::new(Default::default());
        HEADLESS_WINDOW.with(|cell| {
            *cell.borrow_mut() = Some(window.clone());
        });
        Ok(window)
    }

    fn duration_since_start(&self) -> Duration {
        self.start.elapsed()
    }

    fn new_event_loop_proxy(&self) -> Option<Box<dyn slint::platform::EventLoopProxy>> {
        Some(Box::new(TestEventLoopProxy {
            tx: self.tx.clone(),
        }))
    }
}

#[test]
fn test_report_ui_action_error_via_event_loop_proxy() {
    let (tx, rx) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
    slint::platform::set_platform(Box::new(HeadlessEventLoopPlatform {
        start: Instant::now(),
        tx,
    }))
    .expect("dedicated integration test process must set HeadlessEventLoopPlatform");

    // 1. Background thread -> upgrade_in_event_loop -> live AppWindow updates error banner
    let ui = AppWindow::new().unwrap();
    ui.set_overall_status("ALL_CLEAR".into());
    assert!(!ui.get_has_error());

    let ui_weak = ui.as_weak();
    std::thread::spawn(move || {
        report_ui_action_error(&ui_weak, "Telemetry refresh", "spawn failed");
    })
    .join()
    .unwrap();

    // Before pumping the event loop, the banner must not have been mutated off-thread.
    assert!(!ui.get_has_error());

    let mut pumped = 0usize;
    while let Ok(task) = rx.try_recv() {
        task();
        pumped += 1;
    }
    assert_eq!(pumped, 1);
    assert!(ui.get_has_error());
    assert_eq!(
        ui.get_error_message().as_str(),
        "Telemetry refresh failed: spawn failed"
    );
    assert_eq!(ui.get_overall_status().as_str(), "ALL_CLEAR");

    // 2. Dropped Weak<AppWindow>: queued callback must not panic when drained
    let dropped_weak = {
        let temp = AppWindow::new().unwrap();
        temp.as_weak()
    };
    report_ui_action_error(&dropped_weak, "Post-task triage", "window closed");
    while let Ok(task) = rx.try_recv() {
        task();
    }

    // 3. Terminated event loop (receiver dropped): must not panic
    drop(rx);
    report_ui_action_error(&ui.as_weak(), "Post-task triage", "event loop stopped");
}
