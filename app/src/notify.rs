//! Desktop notifications (TERM-20), shown only while NightCarrier is in
//! the background. Sent from a thread, so a slow notification service
//! never holds up the terminal.

/// Show a notification; failures (no notification service) are ignored.
pub fn show(summary: String, body: String) {
    std::thread::spawn(move || {
        let _ = notify_rust::Notification::new()
            .appname("NightCarrier")
            .summary(&summary)
            .body(&body)
            .icon("nightcarrier")
            .show();
    });
}
