slint::include_modules!();

pub fn apply_ui_action_error(ui: &AppWindow, msg: &str) {
    ui.set_has_error(true);
    ui.set_error_message(msg.into());
}

pub fn report_ui_action_error(ui_weak: &slint::Weak<AppWindow>, action_label: &str, err: &str) {
    let msg = format!("{action_label} failed: {err}");
    eprintln!("[syspilot-gui] {msg}");
    if let Err(dispatch_err) = ui_weak.upgrade_in_event_loop(move |ui_inst| {
        apply_ui_action_error(&ui_inst, &msg);
    }) {
        eprintln!(
            "[syspilot-gui] failed to dispatch UI action error to event loop: {dispatch_err}"
        );
    }
}
