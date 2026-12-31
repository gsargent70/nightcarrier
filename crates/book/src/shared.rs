//! Saving settings that another open copy of NightCarrier may have changed
//! since they were read (SET-23): only what this copy changed is put into
//! the file, so a board added in one window isn't lost by a call in the
//! other.

use std::collections::{HashMap, VecDeque};
use std::fs::{File, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use crate::Config;
use crate::rescue::{Trouble, keep_copy};

/// How long another copy may take over its own save. After that it's taken
/// to be stuck, and this one saves anyway.
const LOCK_WAIT: Duration = Duration::from_secs(10);

/// Lists whose order says nothing: each item is there or it isn't.
const SETS: [&str; 2] = ["previewAsked", "builtinFonts"];

/// How a board is called and what's sent to log in. Changed on both sides,
/// they're never mixed: a password must not go to the other one's address,
/// or without its encryption.
const CALLING: [&str; 9] = [
    "address",
    "port",
    "ssh",
    "tls",
    "telnet",
    "sshUser",
    "loginUser",
    "loginSteps",
    "loginKeyring",
];

/// The settings file, and what this copy of the program last read from or
/// wrote to it.
#[derive(Debug)]
pub struct SharedFile {
    path: PathBuf,
    base: Value,
    /// How long to wait for another copy's save.
    wait: Duration,
}

impl SharedFile {
    /// The file at `path`, from which `config` was just read.
    pub fn new(path: PathBuf, config: &Config) -> SharedFile {
        SharedFile {
            path,
            base: value(config),
            wait: LOCK_WAIT,
        }
    }

    /// Put what changed in `config` since the last save into the file.
    pub fn save(&mut self, config: &Config) -> io::Result<()> {
        let ours = value(config);
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let _lock = lock(&self.path, self.wait);
        let merged = match self.theirs()? {
            Some(theirs) if theirs != self.base => merge_settings(&self.base, &ours, &theirs),
            _ => ours.clone(),
        };
        write_whole(&self.path, &serde_json::to_vec_pretty(&merged)?)?;
        self.base = ours;
        Ok(())
    }

    /// What's in the file now; `None` if it's gone or makes no sense. One
    /// with something wrong in it is copied first.
    fn theirs(&self) -> io::Result<Option<Value>> {
        if !self.path.try_exists()? {
            return Ok(None);
        }
        let (config, trouble) = Config::open(&self.path);
        if trouble.is_some() {
            let now = SystemTime::now().duration_since(UNIX_EPOCH);
            keep_copy(&self.path, now.map_or(0, |d| d.as_secs()))?;
        }
        Ok(match trouble {
            Some(Trouble::Unreadable(_)) => None,
            _ => Some(value(&config)),
        })
    }
}

fn value(config: &Config) -> Value {
    serde_json::to_value(config).expect("settings are JSON")
}

/// Only one copy of the program at a time reads and replaces the file.
/// `None` where files can't be locked, or when it takes too long.
fn lock(path: &Path, wait: Duration) -> Option<File> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_extension("json.lock"))
        .ok()?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Some(file),
            Err(TryLockError::WouldBlock) if start.elapsed() < wait => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    }
}

/// A name beside `path` that no other save uses, not even one that couldn't
/// get the lock.
fn temporary(path: &Path) -> PathBuf {
    static SAVES: AtomicU64 = AtomicU64::new(0);
    let n = SAVES.fetch_add(1, Ordering::Relaxed);
    path.with_extension(format!("json.{}-{n}.tmp", std::process::id()))
}

/// Replace the file at `path` with `data`, whole or not at all: on the disk
/// before it takes the old one's place, so a power cut leaves one or the
/// other and never an empty file.
pub(crate) fn write_whole(path: &Path, data: &[u8]) -> io::Result<()> {
    use io::ErrorKind::{InvalidInput, Unsupported};
    let tmp = temporary(path);
    let written = File::create(&tmp).and_then(|mut f| {
        f.write_all(data)?;
        match f.sync_all() {
            // Some network and USB filesystems can't be asked.
            Err(e) if matches!(e.kind(), InvalidInput | Unsupported) => Ok(()),
            done => done,
        }
    });
    let done = written.and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// `theirs` with the changes that lead from `base` to `ours`.
fn merge_settings(base: &Value, ours: &Value, theirs: &Value) -> Value {
    let (base, ours, theirs) = (map(base), map(ours), map(theirs));
    let mut merged = merge_maps(base, ours, theirs);
    let list = |m: &Map<String, Value>, key: &str| {
        m.get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let key = "addressBook";
    merged.insert(
        key.into(),
        merge_book(&list(base, key), &list(ours, key), &list(theirs, key)).into(),
    );
    for key in SETS {
        let (was, now) = (list(base, key), list(ours, key));
        let mut all = list(theirs, key);
        all.retain(|v| now.contains(v) || !was.contains(v));
        for v in now {
            if !was.contains(&v) && !all.contains(&v) {
                all.push(v);
            }
        }
        if all.is_empty() {
            merged.remove(key);
        } else {
            merged.insert(key.into(), all.into());
        }
    }
    // Calls made here and there both count.
    let key = "callStats";
    if let Some(Value::Object(stats)) = merged.get_mut(key) {
        for (board, s) in stats {
            for n in ["calls", "seconds"] {
                let of = |m: &Map<String, Value>| {
                    m.get(key)
                        .and_then(|v| v[board][n].as_u64())
                        .unwrap_or_default()
                };
                let new = of(ours).saturating_sub(of(base));
                let most = if n == "calls" {
                    u64::from(u32::MAX)
                } else {
                    u64::MAX
                };
                s[n] = json!(of(theirs).saturating_add(new).min(most));
            }
        }
    }
    Value::Object(merged)
}

fn map(v: &Value) -> &Map<String, Value> {
    v.as_object().expect("settings are an object")
}

/// Each value from the side that changed it; ours where both did. Values
/// with names in them (each machine's scale, each board's key) are taken
/// one by one.
fn merge_maps(
    base: &Map<String, Value>,
    ours: &Map<String, Value>,
    theirs: &Map<String, Value>,
) -> Map<String, Value> {
    let mut merged = theirs.clone();
    let empty = Map::new();
    let mut keys: Vec<&String> = ours.keys().chain(base.keys()).collect();
    keys.dedup();
    for key in keys {
        let (was, now) = (base.get(key), ours.get(key));
        if was == now {
            continue;
        }
        let inner = |v: Option<&Value>| match v {
            None => Some(empty.clone()),
            Some(Value::Object(m)) => Some(m.clone()),
            Some(_) => None,
        };
        let objects = [was, now, theirs.get(key)];
        if objects.iter().any(|v| v.is_some())
            && objects.iter().flatten().all(|v| v.is_object())
            && let (Some(b), Some(o), Some(t)) = (inner(was), inner(now), inner(theirs.get(key)))
        {
            let m = merge_maps(&b, &o, &t);
            if m.is_empty() {
                merged.remove(key);
            } else {
                merged.insert(key.clone(), Value::Object(m));
            }
            continue;
        }
        match now {
            Some(v) => merged.insert(key.clone(), v.clone()),
            None => merged.remove(key),
        };
    }
    merged
}

/// One entry changed on both sides.
fn merge_entry(base: &Value, ours: &Value, theirs: &Value) -> Value {
    let (base, ours, theirs) = (map(base), map(ours), map(theirs));
    let mut merged = merge_maps(base, ours, theirs);
    if CALLING.iter().any(|k| base.get(*k) != ours.get(*k)) {
        for key in CALLING {
            match ours.get(key) {
                Some(v) => merged.insert(key.into(), v.clone()),
                None => merged.remove(key),
            };
        }
    }
    Value::Object(merged)
}

/// Where each entry of `base` is in `list`, if it's still there. Entries
/// have no number of their own: the same entry is one that's unchanged,
/// else one with its name and address, its address, or its name.
fn places(base: &[Value], list: &[Value]) -> Vec<Option<usize>> {
    let keys: [fn(&Value) -> String; 4] = [
        |e| e.to_string(),
        |e| json!([e["name"], e["address"], e["port"]]).to_string(),
        |e| json!([e["address"], e["port"]]).to_string(),
        |e| e["name"].to_string(),
    ];
    let mut found = vec![None; base.len()];
    let mut taken = vec![false; list.len()];
    for key in keys {
        let mut free: HashMap<String, VecDeque<usize>> = HashMap::new();
        for (i, e) in list.iter().enumerate().filter(|(i, _)| !taken[*i]) {
            free.entry(key(e)).or_default().push_back(i);
        }
        for (e, at) in base.iter().zip(&mut found).filter(|(_, at)| at.is_none()) {
            *at = free.get_mut(&key(e)).and_then(VecDeque::pop_front);
            if let Some(i) = *at {
                taken[i] = true;
            }
        }
    }
    found
}

/// The address book with both sides' changes. An entry deleted on one side
/// and changed on the other stays: a deleted board is easily deleted again.
fn merge_book(base: &[Value], ours: &[Value], theirs: &[Value]) -> Vec<Value> {
    let (in_ours, in_theirs) = (places(base, ours), places(base, theirs));
    // What each entry of ours and theirs comes to.
    let mut our_out: Vec<Option<Value>> = ours.iter().cloned().map(Some).collect();
    let mut their_out: Vec<Option<Value>> = theirs.iter().cloned().map(Some).collect();
    // Whose place in the other list goes with whose.
    let mut partner: Vec<Option<usize>> = vec![None; theirs.len()];
    let mut order = Vec::new();
    for ((was, o), t) in base.iter().zip(&in_ours).zip(&in_theirs) {
        match (*o, *t) {
            (Some(o), Some(t)) => {
                let merged = if ours[o] == *was {
                    theirs[t].clone()
                } else {
                    merge_entry(was, &ours[o], &theirs[t])
                };
                our_out[o] = Some(merged.clone());
                their_out[t] = Some(merged);
                partner[t] = Some(o);
                order.push((o, t));
            }
            (Some(o), None) if ours[o] == *was => our_out[o] = None,
            (None, Some(t)) if theirs[t] == *was => their_out[t] = None,
            _ => {}
        }
    }
    // The same board added on both sides is one board.
    for (t, e) in theirs.iter().enumerate() {
        if partner[t].is_none()
            && their_out[t].is_some()
            && let Some(o) = ours
                .iter()
                .enumerate()
                .position(|(o, x)| x == e && !partner.contains(&Some(o)) && our_out[o].is_some())
        {
            partner[t] = Some(o);
        }
    }
    // Their order, unless this side moved something; what only the other
    // list has goes after the entry it follows there.
    let mut partner_of_ours: Vec<Option<usize>> = vec![None; ours.len()];
    for (t, o) in partner.iter().enumerate() {
        if let Some(o) = o {
            partner_of_ours[*o] = Some(t);
        }
    }
    let moved = in_ours
        .iter()
        .flatten()
        .zip(in_ours.iter().flatten().skip(1))
        .any(|(a, b)| a > b);
    if moved {
        weave(our_out, their_out, &partner)
    } else {
        weave(their_out, our_out, &partner_of_ours)
    }
}

/// `lead`, with the entries only `other` has (those without a `partner` in
/// `lead`) each after the one before it.
fn weave(
    lead: Vec<Option<Value>>,
    other: Vec<Option<Value>>,
    partner: &[Option<usize>],
) -> Vec<Value> {
    // By the place in `lead` they follow: 0 is the start.
    let mut after: Vec<Vec<Value>> = vec![Vec::new(); lead.len() + 1];
    let mut at = 0;
    for (e, partner) in other.into_iter().zip(partner) {
        match (partner, e) {
            (Some(p), _) => at = p + 1,
            (None, Some(e)) => after[at].push(e),
            (None, None) => {}
        }
    }
    let mut after = after.into_iter();
    let mut book = after.next().unwrap_or_default();
    for (e, added) in lead.into_iter().zip(after) {
        book.extend(e);
        book.extend(added);
    }
    book
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Entry;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("nc-shared-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }

        fn file(&self) -> PathBuf {
            self.0.join("config.json")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Two copies of the program started on one settings file with the
    /// boards `names`.
    fn two(name: &str, names: &[&str]) -> (Folder, [(SharedFile, Config); 2]) {
        let dir = Folder::new(name);
        let config = Config {
            address_book: names.iter().map(|n| board(n)).collect(),
            ..Config::default()
        };
        config.save(&dir.file()).unwrap();
        let open = || {
            let c = Config::load(&dir.file()).unwrap();
            (SharedFile::new(dir.file(), &c), c)
        };
        let copies = [open(), open()];
        (dir, copies)
    }

    fn board(name: &str) -> Entry {
        Entry::new(name, &format!("{}.example", name.to_lowercase()), 23)
    }

    fn save((file, config): &mut (SharedFile, Config)) {
        file.save(config).unwrap();
    }

    fn on_disk(dir: &Folder) -> Config {
        Config::load(&dir.file()).unwrap()
    }

    fn names(c: &Config) -> String {
        let all: Vec<&str> = c.address_book.iter().map(|e| e.name.as_str()).collect();
        all.join(" ")
    }

    /// The report: a board added in one copy was lost when the other saved.
    #[test]
    fn both_copies_changes_are_kept() {
        let (dir, [mut a, mut b]) = two("both", &["One", "Two", "Three"]);
        a.1.address_book.insert(1, board("New"));
        a.1.theme = "light".into();
        a.1.ssh_host_keys
            .insert("one.example:22".into(), "key a".into());
        save(&mut a);
        b.1.record_call("two.example", 23, 1_000);
        b.1.set_scale("c64", 3);
        b.1.ssh_host_keys
            .insert("two.example:22".into(), "key b".into());
        save(&mut b);
        // Again from each, with nothing more changed: nothing goes back.
        save(&mut a);
        save(&mut b);
        let c = on_disk(&dir);
        assert_eq!(names(&c), "One New Two Three");
        assert_eq!(c.theme, "light");
        assert_eq!(c.scale_for("c64"), 3);
        assert_eq!(c.ssh_host_keys.len(), 2);
        assert_eq!(c.last_called("two.example", 23), Some(1_000));
    }

    #[test]
    fn calls_from_both_are_counted() {
        let (dir, [mut a, mut b]) = two("calls", &["One"]);
        for copy in [&mut a, &mut b] {
            copy.1.record_call("one.example", 23, 5);
            copy.1.record_call_time("one.example", 23, 60);
            save(copy);
        }
        a.1.record_call("one.example", 23, 9);
        save(&mut a);
        let s = on_disk(&dir).call_stats("one.example", 23).unwrap();
        assert_eq!((s.calls, s.seconds), (3, 120));
    }

    #[test]
    fn a_deleted_board_stays_deleted_and_a_changed_one_stays() {
        let (dir, [mut a, mut b]) = two("deleted", &["One", "Two", "Three"]);
        a.1.address_book.retain(|e| e.name != "Two");
        save(&mut a);
        b.1.record_call("one.example", 23, 5);
        save(&mut b);
        assert_eq!(names(&on_disk(&dir)), "One Three");
        // Deleted here, given notes there.
        b.1.address_book[2].notes = "Good doors".into();
        save(&mut b);
        a.1.address_book.retain(|e| e.name != "Three");
        save(&mut a);
        let c = on_disk(&dir);
        assert_eq!(names(&c), "One Three");
        assert_eq!(c.address_book[1].notes, "Good doors");
        // Deleted here after something else changed there.
        b.1.theme = "light".into();
        save(&mut b);
        a.1.address_book.retain(|e| e.name != "One");
        save(&mut a);
        assert_eq!(names(&on_disk(&dir)), "Three");
    }

    #[test]
    fn one_board_changed_in_both_keeps_both_changes() {
        let (dir, [mut a, mut b]) = two("changed", &["One", "Two"]);
        a.1.address_book[0].notes = "Handle: Greta".into();
        a.1.address_book[0].name = "First".into();
        save(&mut a);
        b.1.address_book[0].echo = true;
        save(&mut b);
        let e = &on_disk(&dir).address_book[0];
        assert_eq!(
            (e.name.as_str(), e.notes.as_str(), e.echo),
            ("First", "Handle: Greta", true)
        );
    }

    /// A password's steps never end up with the other copy's address.
    #[test]
    fn how_a_board_is_called_is_never_mixed() {
        let (dir, [mut a, mut b]) = two("mixed", &["One"]);
        let steps = vec![Default::default()];
        a.1.address_book[0].login_steps = steps;
        a.1.address_book[0].tls = true;
        a.1.address_book[0].notes = "mine".into();
        save(&mut a);
        b.1.address_book[0].address = "elsewhere.example".into();
        save(&mut b);
        let e = &on_disk(&dir).address_book[0];
        assert_eq!(e.address, "elsewhere.example");
        assert!(e.login_steps.is_empty() && !e.tls);
        assert_eq!(e.notes, "mine");
    }

    #[test]
    fn a_moved_board_and_an_added_one() {
        let (dir, [mut a, mut b]) = two("moved", &["One", "Two", "Three"]);
        a.1.address_book.push(board("Four"));
        save(&mut a);
        b.1.address_book.swap(0, 2);
        save(&mut b);
        assert_eq!(names(&on_disk(&dir)), "Three Four Two One");
    }

    #[test]
    fn the_same_board_added_in_both_is_one() {
        let (dir, [mut a, mut b]) = two("same", &["One"]);
        for copy in [&mut a, &mut b] {
            copy.1.address_book.push(board("New"));
            save(copy);
        }
        assert_eq!(names(&on_disk(&dir)), "One New");
    }

    /// Two entries for one address (as a C64 and as a PC, say) stay apart.
    #[test]
    fn twins_stay_apart() {
        let (dir, [mut a, mut b]) = two("twins", &["One"]);
        let mut twin = board("One");
        twin.machine = "ansi".into();
        a.1.address_book.push(twin.clone());
        save(&mut a);
        b.1.address_book[0].notes = "first".into();
        save(&mut b);
        let book = on_disk(&dir).address_book;
        assert_eq!(book.len(), 2);
        assert_eq!((book[0].notes.as_str(), &book[1]), ("first", &twin));
    }

    #[test]
    fn a_set_loses_and_gains() {
        let (dir, [mut a, mut b]) = two("sets", &["One"]);
        a.1.preview_asked.insert("one".into());
        a.1.set_builtin_font("c64");
        save(&mut a);
        b.1.preview_asked.insert("two".into());
        save(&mut b);
        a.1.set_font_path("c64", None);
        save(&mut a);
        let c = on_disk(&dir);
        assert_eq!(c.preview_asked.len(), 2);
        assert!(c.builtin_fonts.is_empty());
    }

    /// A file spoilt while the program runs is kept beside the good one.
    #[test]
    fn a_spoilt_file_is_copied_before_its_replaced() {
        let (dir, [mut a, _]) = two("spoilt", &["One"]);
        std::fs::write(dir.file(), "{ \"theme\": ").unwrap();
        save(&mut a);
        assert_eq!(names(&on_disk(&dir)), "One");
        let kept: Vec<String> = std::fs::read_dir(&dir.0)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("-kept-"))
            .collect();
        assert_eq!(kept.len(), 1, "{kept:?}");
        // And one that's gone is written again.
        std::fs::remove_file(dir.file()).unwrap();
        save(&mut a);
        assert_eq!(names(&on_disk(&dir)), "One");
    }

    /// A save waits for another copy that's slow with its own, and keeps
    /// what that one wrote.
    #[test]
    fn a_slow_save_elsewhere_is_waited_for() {
        let (dir, [mut a, mut b]) = two("slow", &["One"]);
        let held = lock(&dir.file(), LOCK_WAIT).unwrap();
        b.1.address_book.push(board("Mine"));
        let mine = std::thread::spawn(move || save(&mut b));
        std::thread::sleep(Duration::from_secs(3));
        a.1.address_book.push(board("Theirs"));
        write_whole(&dir.file(), &serde_json::to_vec(&a.1).unwrap()).unwrap();
        drop(held);
        mine.join().unwrap();
        assert_eq!(on_disk(&dir).address_book.len(), 3);
    }

    /// Where files can't be locked, saves still don't use one another's
    /// half-written file.
    #[test]
    fn every_save_has_its_own_temporary_file() {
        let path = Path::new("config.json");
        assert_ne!(temporary(path), temporary(path));
        assert_eq!(temporary(path).parent(), path.parent());
    }

    /// Many saves at once, from several copies: none is lost, and nothing
    /// is left behind.
    #[test]
    fn saves_at_the_same_time_are_all_kept() {
        let (dir, _) = two("race", &["One"]);
        let threads: Vec<_> = (0..6)
            .map(|t| {
                let path = dir.file();
                std::thread::spawn(move || {
                    let mut c = Config::load(&path).unwrap();
                    let mut f = SharedFile::new(path, &c);
                    // Sixty saves one after the other take a while on a
                    // slow disk, and the lock isn't first come, first served.
                    f.wait = Duration::from_secs(120);
                    for n in 0..10 {
                        c.address_book.push(board(&format!("T{t}N{n}")));
                        c.record_call("one.example", 23, 5);
                        f.save(&c).unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let c = on_disk(&dir);
        assert_eq!(c.address_book.len(), 61);
        assert_eq!(c.call_stats("one.example", 23).unwrap().calls, 60);
        let left = std::fs::read_dir(&dir.0).unwrap().count();
        assert_eq!(left, 2, "the settings and their lock");
    }
}
