//! Saves the settings on a thread of their own (SET-23): each save waits
//! until the file is on the disk, and with a busy disk that can take many
//! seconds the window mustn't.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use nightcarrier_book::Config;
use nightcarrier_book::shared::SharedFile;

/// Saves one settings file. Dropped, it finishes first.
pub struct Saver {
    /// `None` once it's to stop.
    jobs: Option<Sender<Config>>,
    /// How each save went.
    done: Receiver<Result<(), String>>,
    thread: Option<JoinHandle<()>>,
}

impl Saver {
    /// For the file at `path`, from which `config` was just read. `wake`
    /// is called when a save failed.
    pub fn new(path: PathBuf, config: &Config, wake: impl Fn() + Send + 'static) -> Saver {
        let (jobs, waiting) = mpsc::channel::<Config>();
        let (result, done) = mpsc::channel();
        let mut file = SharedFile::new(path, config);
        let thread = thread::spawn(move || {
            while let Ok(mut config) = waiting.recv() {
                // Only the newest of those that came while one was saved.
                let mut n = 1;
                while let Ok(newer) = waiting.try_recv() {
                    config = newer;
                    n += 1;
                }
                let saved = file.save(&config).map_err(|e| e.to_string());
                let failed = saved.is_err();
                for _ in 0..n {
                    let _ = result.send(saved.clone());
                }
                if failed {
                    wake();
                }
            }
        });
        Saver {
            jobs: Some(jobs),
            done,
            thread: Some(thread),
        }
    }

    /// Save `config` soon.
    pub fn save(&self, config: Config) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(config);
        }
    }

    /// Why a save since the last call failed, if one did.
    pub fn failure(&self) -> Option<String> {
        self.done.try_iter().filter_map(Result::err).last()
    }

    /// Wait for one save, and why it failed: for tests, which look at the
    /// file next.
    #[cfg(test)]
    pub fn wait(&self) -> Option<String> {
        self.done.recv().ok().and_then(Result::err)
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quitting right after a change: the change is saved, and so is the
    /// last of many.
    #[test]
    fn dropped_it_finishes_first() {
        let dir = std::env::temp_dir().join(format!("nc-saver-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        let mut config = Config::default();
        let saver = Saver::new(path.clone(), &config, || {});
        for n in 1..=50 {
            config.dial_pause = n;
            saver.save(config.clone());
        }
        drop(saver);
        assert_eq!(Config::load(&path).unwrap().dial_pause, 50);

        // Where nothing can be saved, it says so.
        let saver = Saver::new(path.join("config.json"), &config, || {});
        saver.save(config);
        assert!(saver.wait().is_some());
        drop(saver);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
