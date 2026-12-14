//! Board status: does each address-book board answer?
//!
//! A check opens a TCP connection to the board and closes it again at once,
//! without reading or sending anything. Boards are checked a few at a time on
//! background threads; results come back through [`Probe::poll`].

use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use nightcarrier_book::board_key;

/// How long to wait for each board.
const TIMEOUT: Duration = Duration::from_secs(8);
/// Boards checked at the same time.
const WORKERS: usize = 8;

/// What is known about one board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardStatus {
    Checking,
    /// It answered, in this many milliseconds.
    Answers(u32),
    /// It didn't; the reason, for the user.
    NoAnswer(String),
}

/// Checks boards and remembers the results until the program quits.
pub struct Probe {
    results: HashMap<String, BoardStatus>,
    tx: Sender<(u64, String, BoardStatus)>,
    rx: Receiver<(u64, String, BoardStatus)>,
    /// Results from an older round are ignored.
    round: u64,
    /// When the current round started.
    pub started: Option<Instant>,
}

impl Default for Probe {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Probe {
            results: HashMap::new(),
            tx,
            rx,
            round: 0,
            started: None,
        }
    }
}

impl Probe {
    /// Check these boards (`(address, port)`). `wake` is called after each
    /// result, to repaint the window.
    pub fn start(
        &mut self,
        boards: impl IntoIterator<Item = (String, u16)>,
        wake: impl Fn() + Send + Sync + 'static,
    ) {
        self.round += 1;
        self.started = Some(Instant::now());
        let mut queue = VecDeque::new();
        let mut seen = std::collections::HashSet::new();
        for (address, port) in boards {
            let key = board_key(&address, port);
            if seen.insert(key.clone()) {
                self.results.insert(key.clone(), BoardStatus::Checking);
                queue.push_back((key, address.trim().to_string(), port));
            }
        }
        let jobs = queue.len();
        let queue = Arc::new(Mutex::new(queue));
        let wake = Arc::new(wake);
        for _ in 0..WORKERS.min(jobs) {
            let (queue, tx, wake, round) =
                (queue.clone(), self.tx.clone(), wake.clone(), self.round);
            thread::spawn(move || {
                loop {
                    let job = queue.lock().map(|mut q| q.pop_front());
                    let Ok(Some((key, address, port))) = job else {
                        break;
                    };
                    let status = check(&address, port, TIMEOUT);
                    if tx.send((round, key, status)).is_err() {
                        break;
                    }
                    wake();
                }
            });
        }
    }

    /// Take in results that have arrived. Returns whether any did.
    pub fn poll(&mut self) -> bool {
        let mut any = false;
        while let Ok((round, key, status)) = self.rx.try_recv() {
            if round == self.round {
                self.results.insert(key, status);
                any = true;
            }
        }
        if !self.busy() {
            self.started = None;
        }
        any
    }

    /// Is a check still running?
    pub fn busy(&self) -> bool {
        self.results.values().any(|s| *s == BoardStatus::Checking)
    }

    /// The status of the board at `address:port`, if it was checked.
    pub fn status(&self, address: &str, port: u16) -> Option<&BoardStatus> {
        self.results.get(&board_key(address, port))
    }

    /// `(answering, checked)` among these boards, counting finished checks only.
    pub fn tally(&self, boards: impl IntoIterator<Item = (String, u16)>) -> (usize, usize) {
        let mut answering = 0;
        let mut checked = 0;
        for (address, port) in boards {
            match self.status(&address, port) {
                Some(BoardStatus::Answers(_)) => {
                    answering += 1;
                    checked += 1;
                }
                Some(BoardStatus::NoAnswer(_)) => checked += 1,
                _ => {}
            }
        }
        (answering, checked)
    }
}

/// Connect to `address:port` and hang up straight away.
pub fn check(address: &str, port: u16, timeout: Duration) -> BoardStatus {
    let start = Instant::now();
    let addrs: Vec<_> = match (address, port).to_socket_addrs() {
        Ok(a) => a.collect(),
        Err(_) => return BoardStatus::NoAnswer("host name not found".into()),
    };
    let mut last = None;
    for a in &addrs {
        match TcpStream::connect_timeout(a, timeout) {
            Ok(s) => {
                drop(s);
                let ms = start.elapsed().as_millis().min(u32::MAX as u128) as u32;
                return BoardStatus::Answers(ms);
            }
            Err(e) => last = Some(e.kind()),
        }
    }
    BoardStatus::NoAnswer(
        match last {
            Some(io::ErrorKind::TimedOut) => "timed out",
            Some(io::ErrorKind::ConnectionRefused) => "refused",
            None => "host name not found",
            _ => "unreachable",
        }
        .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn open_and_closed_ports() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let open = listener.local_addr().unwrap().port();
        assert!(matches!(
            check("127.0.0.1", open, TIMEOUT),
            BoardStatus::Answers(_)
        ));
        // A port that was just free is very likely closed.
        let closed = {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        assert_eq!(
            check("127.0.0.1", closed, TIMEOUT),
            BoardStatus::NoAnswer("refused".into())
        );
        assert_eq!(
            check("no-such-host.invalid", 23, TIMEOUT),
            BoardStatus::NoAnswer("host name not found".into())
        );
    }

    #[test]
    fn rounds_report_every_board_once() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let open = listener.local_addr().unwrap().port();
        let mut probe = Probe::default();
        let boards = vec![
            ("127.0.0.1".to_string(), open),
            ("LOCALHOST.invalid".to_string(), 1),
            ("127.0.0.1".to_string(), open), // the same board twice
        ];
        probe.start(boards, || {});
        assert!(probe.busy());
        let deadline = Instant::now() + Duration::from_secs(20);
        while probe.busy() && Instant::now() < deadline {
            probe.poll();
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!probe.busy());
        assert!(probe.started.is_none());
        assert!(matches!(
            probe.status("127.0.0.1", open),
            Some(BoardStatus::Answers(_))
        ));
        assert!(matches!(
            probe.status("localhost.invalid", 1),
            Some(BoardStatus::NoAnswer(_))
        ));
        assert_eq!(probe.status("127.0.0.1", 9), None);
        assert_eq!(
            probe.tally([
                ("127.0.0.1".into(), open),
                ("localhost.invalid".into(), 1),
                ("x".into(), 2)
            ]),
            (1, 2)
        );
    }
}
