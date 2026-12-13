//! Desktop notifications (TERM-20), shown only while NightCarrier is in
//! the background. Sent from a thread, so a slow notification service
//! never holds up the terminal.

// Tests record notifications instead of showing them (below).
#[cfg(test)]
use notify_rust as _;

#[cfg(test)]
thread_local! {
    /// What tests would have shown, instead of the desktop's notifications.
    pub static SHOWN: std::cell::RefCell<Vec<(String, String)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Show a notification; failures (no notification service) are ignored.
pub fn show(summary: String, body: String) {
    #[cfg(test)]
    SHOWN.with(|s| s.borrow_mut().push((summary, body)));
    #[cfg(not(test))]
    std::thread::spawn(move || {
        let _ = notify_rust::Notification::new()
            .appname("NightCarrier")
            .summary(&summary)
            .body(&body)
            .icon("nightcarrier")
            .show();
    });
}
