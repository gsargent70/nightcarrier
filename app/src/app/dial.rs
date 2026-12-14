//! The dial queue: call several boards in turn until one answers, as the
//! dialing directories of the modem days did. Single-line boards are
//! often busy; this keeps trying so the user doesn't have to.

use super::*;

/// How much longer than the connect timeout (CONN-11) a call may take to
/// get through before the next board is tried: a connection gives up by
/// itself, so this only catches one stuck after connecting (an SSH
/// handshake that never ends).
const DIAL_GRACE: Duration = Duration::from_secs(5);
/// A board that hangs up within this long of answering was busy (all its
/// nodes in use); one that keeps the line longer has answered.
const BUSY_WINDOW: Duration = Duration::from_secs(10);
/// The rounds and pause the setup window offers.
pub(super) const ROUNDS: std::ops::RangeInclusive<u8> = 1..=99;
pub(super) const PAUSE: std::ops::RangeInclusive<u16> = 5..=600;

/// The state of the line, as the queue sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    /// No session (never started, failed or hung up).
    Idle,
    Connecting,
    /// Connected, or the board is asking something (an SSH host key or
    /// password), which means it answered.
    Connected,
    /// Connected and a file transfer has started: a busy board never gets
    /// that far, however soon it hangs up afterwards.
    InUse,
}

/// What the queue wants done.
#[derive(Debug, PartialEq)]
pub(super) enum Action {
    None,
    /// Call this board (hanging up any call in progress).
    Dial(Box<Entry>),
    /// Hang up any call in progress and wait for the next round.
    Pause,
    /// The board answered: the queue is finished.
    Answered(String),
    /// No board answered in all the rounds.
    GaveUp(u32),
}

enum Phase {
    Dialing {
        started: Instant,
        connected: Option<Instant>,
    },
    Pausing {
        until: Instant,
    },
}

pub(super) struct DialQueue {
    boards: Vec<Entry>,
    /// The board being called, or called next.
    next: usize,
    /// Counted from 1.
    round: u32,
    rounds: u32,
    pause: Duration,
    /// How long a call may take to get through.
    timeout: Duration,
    phase: Phase,
}

impl DialQueue {
    /// A queue calling `boards` (at least one) in order, and the first
    /// board to call.
    pub fn start(
        boards: Vec<Entry>,
        rounds: u32,
        pause: Duration,
        timeout: Duration,
        now: Instant,
    ) -> Option<(DialQueue, Entry)> {
        let first = boards.first()?.clone();
        let q = DialQueue {
            boards,
            next: 0,
            round: 1,
            rounds: rounds.max(1),
            pause,
            timeout,
            phase: Phase::Dialing {
                started: now,
                connected: None,
            },
        };
        Some((q, first))
    }

    /// Move on, given the state of the line now.
    pub fn step(&mut self, now: Instant, line: Line) -> Action {
        match &mut self.phase {
            Phase::Pausing { until } => {
                if now < *until {
                    return Action::None;
                }
                self.phase = Phase::Dialing {
                    started: now,
                    connected: None,
                };
                Action::Dial(Box::new(self.boards[self.next].clone()))
            }
            Phase::Dialing { started, connected } => match line {
                Line::InUse => Action::Answered(self.boards[self.next].name.clone()),
                Line::Connected => {
                    let since = *connected.get_or_insert(now);
                    if now.duration_since(since) >= BUSY_WINDOW {
                        Action::Answered(self.boards[self.next].name.clone())
                    } else {
                        Action::None
                    }
                }
                Line::Connecting if now.duration_since(*started) < self.timeout => Action::None,
                // No answer in time, refused, or answered and hung up at
                // once (busy).
                Line::Connecting | Line::Idle => self.advance(now),
            },
        }
    }

    fn advance(&mut self, now: Instant) -> Action {
        self.next += 1;
        if self.next < self.boards.len() {
            self.phase = Phase::Dialing {
                started: now,
                connected: None,
            };
            return Action::Dial(Box::new(self.boards[self.next].clone()));
        }
        self.next = 0;
        if self.round >= self.rounds {
            return Action::GaveUp(self.rounds);
        }
        self.round += 1;
        self.phase = Phase::Pausing {
            until: now + self.pause,
        };
        Action::Pause
    }

    /// For the status bar.
    pub fn status(&self, now: Instant) -> String {
        let n = self.boards.len();
        match self.phase {
            Phase::Pausing { until } => {
                let secs = until.saturating_duration_since(now).as_secs_f32().ceil();
                format!(
                    "Dial queue: no answer. Calling again in {secs:.0} s (round {} of {}). \
                     Alt+H stops.",
                    self.round, self.rounds
                )
            }
            Phase::Dialing { .. } => {
                let name = &self.boards[self.next].name;
                let place = if n == 1 {
                    format!("try {} of {}", self.round, self.rounds)
                } else {
                    format!(
                        "board {} of {n}, round {} of {}",
                        self.next + 1,
                        self.round,
                        self.rounds
                    )
                };
                format!("Dial queue: calling {name} ({place}). Alt+H stops.")
            }
        }
    }
}

/// The setup window: which boards to call, and how often.
pub(super) struct DialSetup {
    /// Per address-book entry.
    ticked: Vec<bool>,
    filter: String,
}

impl App {
    /// Open the setup window with the address book's selected board ticked.
    pub(super) fn open_dial_setup(&mut self) {
        let mut ticked = vec![false; self.config.address_book.len()];
        if let Some(t) = ticked.get_mut(self.selected) {
            *t = true;
        }
        self.windows.dial_setup = Some(DialSetup {
            ticked,
            filter: String::new(),
        });
        self.windows.show_book = false;
        self.windows.failure = None;
    }

    /// Start calling `boards` in turn.
    pub(super) fn start_dial(&mut self, ctx: &egui::Context, boards: Vec<Entry>) {
        let rounds = u32::from(self.config.dial_rounds);
        let pause = Duration::from_secs(self.config.dial_pause.into());
        let timeout = self.connect_timeout() + DIAL_GRACE;
        let Some((queue, first)) = DialQueue::start(boards, rounds, pause, timeout, Instant::now())
        else {
            return;
        };
        self.windows.dial_setup = None;
        self.windows.show_book = false;
        self.connect(ctx, first);
        self.status = queue.status(Instant::now());
        self.dial = Some(queue);
    }

    /// Stop the queue (Alt+H). Returns whether one was running.
    pub(super) fn stop_dial(&mut self) -> bool {
        self.dial.take().is_some()
    }

    fn dial_line(&self) -> Line {
        if self.session.is_none() {
            Line::Idle
        } else if self.is_connected() && self.transfer.is_some() {
            Line::InUse
        } else if self.is_connected() || self.windows.prompt.is_some() {
            Line::Connected
        } else {
            Line::Connecting
        }
    }

    /// Each frame, while a queue runs.
    pub(super) fn step_dial(&mut self, ctx: &egui::Context) {
        let line = self.dial_line();
        let now = Instant::now();
        let Some(queue) = &mut self.dial else { return };
        match queue.step(now, line) {
            Action::None => {}
            Action::Dial(entry) => {
                // `connect` ends any queue; this one goes on.
                let queue = self.dial.take();
                self.connect(ctx, *entry);
                self.dial = queue;
            }
            Action::Pause => {
                if self.session.is_some() {
                    self.disconnect("");
                }
            }
            Action::Answered(name) => {
                self.dial = None;
                self.notify(
                    format!("{name} answered"),
                    "The dial queue got through.".into(),
                );
                return;
            }
            Action::GaveUp(rounds) => {
                self.dial = None;
                if self.session.is_some() {
                    self.disconnect("");
                }
                self.windows.failure = None;
                self.status = if rounds == 1 {
                    "Dial queue: no board answered.".to_string()
                } else {
                    format!("Dial queue: no board answered in {rounds} tries each.")
                };
                // Said where the user is, as the good news is.
                self.notify("No board answered".into(), self.status.clone());
                return;
            }
        }
        if let Some(queue) = &self.dial {
            // The queue deals with failed calls itself.
            self.windows.failure = None;
            if self.dial_line() != Line::Connected {
                self.status = queue.status(now);
            }
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    /// Terminal → Dial queue…: pick the boards.
    pub(super) fn dial_window(&mut self, ctx: &egui::Context) {
        let Some(setup) = &mut self.windows.dial_setup else {
            return;
        };
        let book = &self.config.address_book;
        setup.ticked.resize(book.len(), false);
        let mut open = true;
        let mut start = false;
        let mut cancel = false;
        egui::Window::new("Dial queue")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.label(
                    "Tick the boards to call. NightCarrier calls each in turn and \
                     stops at the first one that answers.",
                );
                ui.weak(
                    "A board that doesn't answer within 30 seconds, or hangs up \
                     within 10 (all nodes busy), counts as no answer.",
                );
                ui.add_space(4.0);
                crate::theme::named(
                    ui.add(
                        egui::TextEdit::singleline(&mut setup.filter)
                            .hint_text("Filter…")
                            .desired_width(f32::INFINITY),
                    ),
                    "Filter the boards",
                );
                let filter = setup.filter.trim().to_lowercase();
                let shown: Vec<usize> = (0..book.len())
                    .filter(|&i| book::entry_matches(&book[i], &filter))
                    .collect();
                egui::ScrollArea::vertical()
                    .id_salt("dial-list")
                    .max_height(260.0)
                    .min_scrolled_height(260.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if shown.is_empty() {
                            ui.weak(if book.is_empty() {
                                "The address book is empty."
                            } else {
                                "No board matches the filter."
                            });
                        }
                        for &i in &shown {
                            let e = &book[i];
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut setup.ticked[i], &e.name);
                                ui.weak(e.target());
                            });
                        }
                    });
                ui.horizontal(|ui| {
                    if ui.button("Tick all shown").clicked() {
                        for &i in &shown {
                            setup.ticked[i] = true;
                        }
                    }
                    if ui.button("Clear").clicked() {
                        setup.ticked.iter_mut().for_each(|t| *t = false);
                    }
                });
                ui.add_space(4.0);
                egui::Grid::new("dial-options")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Tries per board");
                        crate::theme::named(
                            ui.add(
                                egui::DragValue::new(&mut self.config.dial_rounds).range(ROUNDS),
                            ),
                            "Tries per board",
                        );
                        ui.end_row();
                        ui.label("Wait between rounds");
                        crate::theme::named(
                            ui.add(
                                egui::DragValue::new(&mut self.config.dial_pause)
                                    .range(PAUSE)
                                    .suffix(" s"),
                            ),
                            "Wait between rounds",
                        );
                        ui.end_row();
                    });
                ui.add_space(8.0);
                let count = setup.ticked.iter().filter(|&&t| t).count();
                ui.horizontal(|ui| {
                    let label = match count {
                        0 => "Start dialing".to_string(),
                        1 => "Dial 1 board".to_string(),
                        n => format!("Dial {n} boards"),
                    };
                    if crate::theme::primary(ui, count > 0, &label)
                        .on_disabled_hover_text("Tick at least one board")
                        .clicked()
                    {
                        start = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        if start {
            let boards: Vec<Entry> = self
                .config
                .address_book
                .iter()
                .zip(&setup.ticked)
                .filter(|(_, t)| **t)
                .map(|(e, _)| e.clone())
                .collect();
            self.save_config();
            self.start_dial(ctx, boards);
        } else if cancel || !open {
            self.windows.dial_setup = None;
            self.save_config();
            self.windows.show_book = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boards(n: usize) -> Vec<Entry> {
        (0..n)
            .map(|i| Entry::new(&format!("Board {i}"), "bbs.example.org", 6400 + i as u16))
            .collect()
    }

    fn dialed(a: Action) -> String {
        match a {
            Action::Dial(e) => e.name,
            other => panic!("expected a call, got {other:?}"),
        }
    }

    #[test]
    fn calls_each_board_in_turn_then_pauses_between_rounds() {
        let t = Instant::now();
        let pause = Duration::from_secs(30);
        let (mut q, first) =
            DialQueue::start(boards(2), 2, pause, Duration::from_secs(30), t).unwrap();
        assert_eq!(first.name, "Board 0");
        assert!(q.status(t).contains("board 1 of 2, round 1 of 2"));
        // Still connecting: wait.
        assert_eq!(
            q.step(t + Duration::from_secs(5), Line::Connecting),
            Action::None
        );
        // Refused: the next board straight away.
        assert_eq!(
            dialed(q.step(t + Duration::from_secs(6), Line::Idle)),
            "Board 1"
        );
        // No answer in 30 s: the round is over, so wait.
        let t2 = t + Duration::from_secs(40);
        assert_eq!(q.step(t2, Line::Connecting), Action::Pause);
        assert!(
            q.status(t2)
                .contains("Calling again in 30 s (round 2 of 2)")
        );
        assert_eq!(
            q.step(t2 + Duration::from_secs(29), Line::Idle),
            Action::None
        );
        let t3 = t2 + pause;
        assert_eq!(dialed(q.step(t3, Line::Idle)), "Board 0");
        assert_eq!(dialed(q.step(t3, Line::Idle)), "Board 1");
        // The last round is over.
        assert_eq!(q.step(t3, Line::Idle), Action::GaveUp(2));
    }

    #[test]
    fn a_board_that_hangs_up_at_once_was_busy() {
        let t = Instant::now();
        let (mut q, _) =
            DialQueue::start(boards(2), 1, Duration::ZERO, Duration::from_secs(30), t).unwrap();
        assert_eq!(
            q.step(t + Duration::from_secs(1), Line::Connected),
            Action::None
        );
        // "All nodes busy", then it hangs up.
        assert_eq!(
            dialed(q.step(t + Duration::from_secs(3), Line::Idle)),
            "Board 1"
        );
        // This one keeps the line: it answered.
        let t2 = t + Duration::from_secs(4);
        assert_eq!(q.step(t2, Line::Connected), Action::None);
        assert_eq!(
            q.step(t2 + BUSY_WINDOW, Line::Connected),
            Action::Answered("Board 1".into())
        );
    }

    /// A transfer starting means the board answered, even if it hangs up
    /// within the busy window afterwards (a short session, not a busy
    /// signal).
    #[test]
    fn a_transfer_means_the_board_answered() {
        let t = Instant::now();
        let (mut q, _) =
            DialQueue::start(boards(2), 2, Duration::ZERO, Duration::from_secs(30), t).unwrap();
        assert_eq!(q.step(t, Line::Connected), Action::None);
        let t2 = t + Duration::from_secs(2);
        assert_eq!(q.step(t2, Line::InUse), Action::Answered("Board 0".into()));
    }

    #[test]
    fn one_board_is_redialed() {
        let t = Instant::now();
        let (mut q, _) =
            DialQueue::start(boards(1), 3, Duration::ZERO, Duration::from_secs(30), t).unwrap();
        assert!(q.status(t).contains("try 1 of 3"));
        assert_eq!(q.step(t, Line::Idle), Action::Pause);
        assert_eq!(dialed(q.step(t, Line::Idle)), "Board 0");
        assert!(q.status(t).contains("try 2 of 3"));
        assert_eq!(q.step(t, Line::Idle), Action::Pause);
        assert_eq!(dialed(q.step(t, Line::Idle)), "Board 0");
        assert_eq!(q.step(t, Line::Idle), Action::GaveUp(3));
    }

    #[test]
    fn nothing_to_call() {
        assert!(
            DialQueue::start(
                Vec::new(),
                3,
                Duration::ZERO,
                Duration::from_secs(30),
                Instant::now()
            )
            .is_none()
        );
    }
}
