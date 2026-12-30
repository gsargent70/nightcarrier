use super::*;
use nightcarrier_core::{Attrs, Key, Mods};
use page::{DELIMITER, HIDDEN, MOSAIC, SEPARATED, ZONE_LINE, part};

struct Term(Minitel, Screen);

impl Term {
    fn new(bytes: &[u8]) -> Term {
        let mut t = Term(Minitel::new(), Screen::new(COLS, ROWS, true));
        t.feed(bytes);
        t
    }
    fn feed(&mut self, bytes: &[u8]) {
        self.0.feed(bytes, &mut self.1);
    }
    /// The cell at a row and column as the specification counts them.
    fn cell(&self, row: usize, col: usize) -> Cell {
        self.1.viewport_rows()[row].cells[col - 1]
    }
    fn ch(&self, row: usize, col: usize) -> char {
        export::fallback_char(&self.cell(row, col))
    }
    /// Row and column of the cursor, counted the same way.
    fn at(&self) -> (usize, usize) {
        let (r, c) = self.1.cursor();
        (r - self.1.top(), c + 1)
    }
    fn text(&self, row: usize) -> String {
        let text = export::to_text(&self.1.viewport_rows());
        text.lines().nth(row).unwrap_or("").to_string()
    }
}

#[test]
fn positions() {
    // The specification's example: "A" in row 5, column 25, both ways.
    let t = Term::new(b"\x1f\x45\x59A");
    assert_eq!((t.ch(5, 25), t.at()), ('A', (5, 26)));
    let t = Term::new(b"\x1b[5;25HA");
    assert_eq!(t.ch(5, 25), 'A');
    assert_eq!(Term::new(b"\x1f12").at(), (12, 1), "the older form");
    for bad in [
        &b"\x1f\x7f\x41"[..],
        b"\x1f\x45\x40",
        b"\x1f\x45\x7f",
        b"\x1f99",
    ] {
        assert_eq!(Term::new(bad).at(), (1, 1), "off the page: ignored");
    }
    assert_eq!(Term::new(b"\x1b[99B\x1b[99C").at(), (24, 40));
    assert_eq!(Term::new(b"\x1b[99B\x1b[2A\x1b[5C\x1b[D").at(), (22, 5));
}

#[test]
fn edges_wrap() {
    assert_eq!(Term::new(b"\x08").at(), (24, 40));
    assert_eq!(Term::new(b"\x08\x09").at(), (1, 1));
    assert_eq!(Term::new(b"\x0b").at(), (24, 1));
    assert_eq!(Term::new(b"\x0b\x0a").at(), (1, 1));
    let t = Term::new(&[&b"\x1fXA"[..], &[b'x'; 41]].concat());
    assert_eq!((t.at(), t.ch(1, 1)), ((1, 2), 'x'), "row 24 to row 1");
}

#[test]
fn roll_mode_scrolls_and_leaves_row_0() {
    let mut t = Term::new(b"\x1f@AS\x0aone\x1b:iC\x1fXAlast\x0a\x0dnew");
    assert_eq!((t.ch(0, 1), t.ch(1, 1)), ('S', ' '));
    assert_eq!((t.text(23), t.text(24)), ("last".into(), "new".into()));
    assert_eq!(t.0.take_reply(), b"\x1b:s\x42");
    t.feed(b"\x1fAA\x0btop");
    let wrapped = Term::new(&[&b"\x1b:iC\x1fWAup\x1fXA"[..], &[b'x'; 41]].concat());
    assert_eq!(
        (wrapped.text(22), wrapped.text(24)),
        ("up".into(), "x".into())
    );
    assert_eq!((t.text(1), t.text(24)), ("top".into(), "last".into()));
}

#[test]
fn row_0() {
    let mut t = Term::new(b"\x1fCEab\x1bA\x1f@A\x1bBhi\x0ac");
    assert_eq!((t.ch(0, 1), t.cell(0, 1).fg), ('h', 2));
    assert_eq!(
        (t.ch(3, 7), t.cell(3, 7).fg),
        ('c', 1),
        "place and pen are back"
    );
    t.feed(b"\x0c");
    assert_eq!(
        (t.ch(0, 1), t.ch(3, 7)),
        ('h', ' '),
        "clearing leaves row 0"
    );
    t.feed(&[&b"\x1f@A"[..], &[b'x'; 45], b"\x09\x0b"].concat());
    assert_eq!(t.at(), (0, 40), "and it doesn't wrap");
    assert_eq!(t.ch(1, 1), ' ');
}

#[test]
fn repeats() {
    // The specification's examples.
    let t = Term::new(b"\x19Ae\x12J.");
    assert_eq!(t.text(1), "èèèèèèèèèèè.");
    let t = Term::new(b"-\x12g");
    assert_eq!(t.text(1), "-".repeat(40), "a whole row");
    let t = Term::new(b"\x0e\x1bB\x5f\x1bA\x12J\x1bB\x12L");
    let colours: Vec<u8> = (1..=24).map(|c| t.cell(1, c).fg).collect();
    assert_eq!(colours[0], 2);
    assert!(colours[1..11].iter().all(|&c| c == 1));
    assert!(colours[11..23].iter().all(|&c| c == 2));
    assert_eq!((t.ch(1, 23), t.ch(1, 24)), ('█', ' '));
}

#[test]
fn backgrounds_wait_for_a_space() {
    // The specification's example: only the first space is a delimiter.
    let t = Term::new(b"ab\x1bScd  e");
    assert_eq!((t.cell(1, 3).bg, t.cell(1, 4).bg), (0, 0), "not yet");
    assert_eq!((t.cell(1, 5).bg, t.cell(1, 7).bg), (3, 3));
    assert_ne!(t.cell(1, 5).code & DELIMITER, 0);
    assert_eq!(t.cell(1, 6).code & DELIMITER, 0);
    // A mosaic has its background at once, and the text after takes it.
    let t = Term::new(b"\x0e\x1bT!\x0fx");
    assert_eq!((t.cell(1, 1).bg, t.cell(1, 2).bg), (4, 4));
    // Writing over a delimiter ends what it started.
    let t = Term::new(b"\x1bS abc\x0dX");
    assert_eq!((t.cell(1, 1).bg, t.cell(1, 3).bg), (0, 0));
    // Nothing carries over to the next row.
    let t = Term::new(b"\x1bS a\x0a\x0db");
    assert_eq!((t.cell(1, 2).bg, t.cell(2, 1).bg), (3, 0));
}

#[test]
fn underline_and_concealing_are_zones() {
    let mut t = Term::new(b"\x1bZ ab\x1bY c\x1bX secret\x1b_ d");
    assert_eq!(
        t.cell(1, 1).code & (ZONE_LINE | DELIMITER),
        ZONE_LINE | DELIMITER
    );
    assert_ne!(
        t.0.glyph(&t.cell(1, 2)),
        t.0.glyph(&Term::new(b"a").cell(1, 1))
    );
    assert_eq!(t.cell(1, 5).code & ZONE_LINE, 0);
    assert_eq!(t.text(1), " ab c        d");
    assert_ne!(t.cell(1, 6).code & HIDDEN, 0);
    t.feed(b"\x1b# _");
    assert_eq!(t.text(1), " ab c secret d", "the service reveals it");
    t.feed(b"\x1b# X");
    assert_eq!(t.text(1), " ab c        d");
}

#[test]
fn inversion_flashing_and_colour_are_per_character() {
    let t = Term::new(b"\x1bA\x1b]\x1bHa\x1b\\\x1bIb");
    let (a, b) = (t.cell(1, 1), t.cell(1, 2));
    assert_eq!((a.fg, a.bg, a.attrs), (0, 1, Attrs::BLINK));
    assert_eq!((b.fg, b.bg, b.attrs), (1, 0, Attrs::NONE));
}

#[test]
fn enlarged_text() {
    // Double height grows upwards.
    let t = Term::new(b"\x1fEA\x1bMA");
    assert_eq!((part(t.cell(4, 1).code), part(t.cell(5, 1).code)), (1, 2));
    assert_eq!(t.at(), (5, 2));
    let t = Term::new(b"\x1fEA\x1bNAB");
    assert_eq!((part(t.cell(5, 1).code), part(t.cell(5, 2).code)), (3, 4));
    assert_eq!((t.ch(5, 3), t.at()), ('B', (5, 5)));
    let t = Term::new(b"\x1fEA\x1bOMINITEL");
    assert_eq!(part(t.cell(4, 2).code), 6);
    assert_eq!((t.text(4), t.text(5)), (String::new(), "MINITEL".into()));
    // Not on row 1, and no double width in column 40.
    assert_eq!(part(Term::new(b"\x1bMA").cell(1, 1).code), 0);
    let t = Term::new(b"\x1fEh\x1bOA");
    assert_eq!(
        (part(t.cell(5, 40).code), t.at()),
        (2, (7, 1)),
        "wraps two rows"
    );
    let t = Term::new(b"\x1fWh\x1bMAB");
    assert_eq!((t.ch(2, 1), t.at()), ('B', (2, 2)), "row 23 to row 2");
    // Mosaics end it.
    let t = Term::new(b"\x1fEA\x1bO\x0e!\x0fA");
    assert_eq!((part(t.cell(5, 1).code), part(t.cell(5, 2).code)), (0, 0));
}

#[test]
fn mosaics() {
    let t = Term::new(b"\x0e\x21\x60\x40\x5f\x7f\x1bZ!\x0f\x0e!");
    assert_eq!(t.cell(1, 1).code & (MOSAIC | 63), MOSAIC | 1);
    assert_eq!(t.cell(1, 2).code & 63, 32);
    assert_eq!(t.cell(1, 3).code & 63, 32, "$40 is $60 again");
    assert_eq!((t.ch(1, 4), t.ch(1, 5)), ('█', '█'));
    assert_ne!(t.cell(1, 6).code & SEPARATED, 0);
    assert_eq!(t.cell(1, 7).code & SEPARATED, 0, "SI ends separation");
}

#[test]
fn accents_and_symbols() {
    let t = Term::new(b"\x19Be\x19Kc\x16Aa\x19Hu\x19#\x19z\x19.\x19BE\x19!");
    assert_eq!(t.text(1), "éçàü£œ→E_");
    // A control code works, and the accent is dropped.
    assert_eq!(Term::new(b"\x19B\x09e").text(1), " e");
    assert_eq!(Term::new(b"a\x7f\x1a").text(1), "a██");
}

#[test]
fn clearing_and_filling() {
    let t = Term::new(b"\x1bT a\x18");
    assert!(
        (1..=40).all(|c| t.cell(1, c).bg == 4),
        "to the end of the row"
    );
    assert_eq!(t.at(), (1, 3));
    let base = b"\x1fAAone\x1fBAtwo\x1fCAthree\x1fBB";
    let rows = |more: &[u8]| {
        let t = Term::new(&[&base[..], more].concat());
        [t.text(1), t.text(2), t.text(3)].join("/")
    };
    assert_eq!(rows(b"\x1b[J"), "one/t/");
    assert_eq!(rows(b"\x1b[1J"), "/  o/three");
    assert_eq!(rows(b"\x1b[2J"), "//");
    assert_eq!(rows(b"\x1b[K"), "one/t/three");
    assert_eq!(rows(b"\x1b[1K"), "one/  o/three");
    assert_eq!(rows(b"\x1b[2K"), "one//three");
    assert_eq!(rows(b"\x1b[P"), "one/to/three");
    assert_eq!(rows(b"\x1b[2@"), "one/t  wo/three");
    assert_eq!(rows(b"\x1b[4hXY\x1b[4lZ"), "one/tXYZo/three");
    assert_eq!(rows(b"\x1b[M"), "one/three/");
    assert_eq!(rows(b"\x1b[L"), "one//two");
    assert_eq!(
        rows(b"\x1b[?25l\x1b[7q"),
        "one/two/three",
        "unknown: ignored"
    );
}

#[test]
fn unfinished_and_unknown_sequences() {
    assert_eq!(
        Term::new(b"\x1b(@\x1b)cA\x13AB\x1b5xC\x1bcD").text(1),
        "ABCD"
    );
    assert_eq!(Term::new(b"\x1b%hidden\x0c\x1b%@A").text(1), "A");
    assert_eq!(Term::new(b"\x1b\x00A\x1f\x00C\x00Cx").text(3), "  x");
    assert_eq!(Term::new(b"\x1f\x43\x0dA").text(1), "A", "CR ends the US");
    assert_eq!(Term::new(b"\x1b:f\x03abcd").text(1), "d", "three let past");
}

#[test]
fn questions_are_answered() {
    let mut t = Term::new(b"\x1fEY\x1ba");
    assert_eq!(t.0.take_reply(), b"\x1f\x45\x59");
    t.feed(b"\x1b9{");
    assert_eq!(t.0.take_reply(), protocol::IDENTITY);
    t.feed(b"\x11\x1bA\x1b9\x7fx");
    assert_eq!(t.0.take_reply(), b"\x13\x5e");
    assert_eq!(
        (t.cell(5, 25).fg, t.0.cursor().shape),
        (7, CursorShape::Hidden)
    );
}

#[test]
fn typing() {
    let mut t = Term::new(b"");
    let typed = |t: &mut Term, ch| t.0.text_input(ch, &mut t.1).unwrap();
    assert_eq!(typed(&mut t, 'a'), b"A", "capitals at first");
    t.feed(b"\x1b:iE");
    assert_eq!(typed(&mut t, 'a'), b"a");
    assert_eq!(typed(&mut t, 'é'), b"\x19Be");
    assert_eq!(typed(&mut t, '日'), b"");
    assert_eq!(t.text(1), "", "no echo of its own");
    t.feed(b"\x1b;aXQ");
    typed(&mut t, 'é');
    assert_eq!(t.text(1), "é", "until the service asks for it");
    // Locked, only Connexion/Fin gets out.
    t.feed(b"\x1b;`YQ");
    assert_eq!(typed(&mut t, 'a'), b"");
    let end = KeyEvent::down(Key::End, Mods::default());
    assert_eq!(t.0.key(&end, &mut t.1), Some(vec![0x13, 0x49]));
    assert_eq!(
        t.0.encode_paste("Été\r\n日"),
        (b"Et\x19Be\x13A".to_vec(), 1)
    );
}

#[test]
fn a_page_comes_back_from_its_own_bytes() {
    let page: &[u8] =
        b"\x1f@Aservice\x0a\x1fBC\x1bT \x1bOBig\x1bL\x1bA red\x18\x1fDA\x0e\x1bBab\x1bZcd\
        \x1bQ!\x0f after\x1fFA\x1bZ lined\x1bY \x1bX hid\x1b_ \x1b]inv\x1b\\\x1bHflash\
        \x1fHA\x19Be\x19z\x19,\x7f_`~\x1fJA\x1bM\x1b]tall\x0e!\x0f\x1bM\x1b]x\x1b\\\x1bNwide\x1fXAend";
    let t = Term::new(page);
    let rows = t.1.viewport_rows();
    let bytes = t.0.export(&rows, ExportFormat::Native);
    let again = Term::new(&bytes);
    for (r, (a, b)) in rows.iter().zip(again.1.viewport_rows()).enumerate() {
        assert_eq!(*a, b, "row {r}");
    }
    assert!(looks_like(&bytes) && looks_like(page));
    assert!(!looks_like(b"\x0c\x1bAViewdata\r\n\x1f"));
}

#[test]
fn pages_go_into_the_history_once() {
    let mut m = Minitel::new();
    let mut s = m.new_screen(false);
    m.feed(b"\x0c\x0c", &mut s);
    assert_eq!(s.top(), 0, "an empty page isn't kept");
    m.feed(b"one\x0c\x0ctwo", &mut s);
    assert_eq!(s.top(), ROWS + 1);
    let text = export::to_text(s.rows());
    assert!(text.contains("one") && text.contains("two"));
    // Every page's service row is above it; a reset starts afresh.
    m.reset();
    assert_eq!(m.cursor().shape, CursorShape::Hidden);
}
