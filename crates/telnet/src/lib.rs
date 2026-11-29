#![forbid(unsafe_code)]
//! Sans-IO Telnet client codec (RFC 854 / 855, with RFC 1143-style loop
//! avoidance).
//!
//! [`Telnet::decode`] splits bytes from the server into application data
//! and negotiation replies; [`Telnet::encode`] escapes application data for
//! the wire. Option policy, aimed at 8-bit retro BBSes:
//!
//! | option | we do (`WILL`) | server may (`DO`) |
//! |---|---|---|
//! | BINARY (0) | yes | yes — 8-bit data (PETSCII, file transfers) |
//! | ECHO (1) | no | yes — the server echoes |
//! | SGA (3) | yes | yes |
//! | TTYPE (24) | yes — answers with the configured terminal type | — |
//! | NAWS (31) | yes — reports the configured columns × rows | — |
//!
//! Everything else is refused. A request that matches the current state gets
//! no reply, and answers to our own requests are not answered again, so the
//! two sides cannot loop.

pub const IAC: u8 = 255;
pub const DONT: u8 = 254;
pub const DO: u8 = 253;
pub const WONT: u8 = 252;
pub const WILL: u8 = 251;
pub const SB: u8 = 250;
pub const SE: u8 = 240;

pub const OPT_BINARY: u8 = 0;
pub const OPT_ECHO: u8 = 1;
pub const OPT_SGA: u8 = 3;
pub const OPT_TTYPE: u8 = 24;
pub const OPT_NAWS: u8 = 31;

const TTYPE_IS: u8 = 0;
const TTYPE_SEND: u8 = 1;

/// Longest subnegotiation kept; longer ones are truncated (and ignored).
const MAX_SB: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Parse {
    Data,
    /// Previous byte was CR (non-binary: a following NUL is padding).
    Cr,
    Iac,
    /// IAC WILL/WONT/DO/DONT seen; waiting for the option byte.
    Verb(u8),
    Sb,
    SbIac,
}

/// Result of decoding a chunk from the server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decoded {
    /// Application data, with Telnet commands removed.
    pub data: Vec<u8>,
    /// Negotiation bytes to send back to the server as-is (not encoded).
    pub reply: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default)]
struct OptState {
    /// Option is enabled on this side.
    on: bool,
    /// We asked to change it and are waiting for the answer.
    pending: bool,
}

#[derive(Clone, Debug)]
pub struct Telnet {
    parse: Parse,
    sb: Vec<u8>,
    /// Options *we* perform (WILL/WONT side).
    us: [OptState; 256],
    /// Options the *server* performs (DO/DONT side).
    him: [OptState; 256],
    term_type: String,
    cols: u16,
    rows: u16,
}

impl Telnet {
    /// `term_type` is sent for TTYPE (e.g. `"PETSCII"`); `cols`×`rows` for NAWS.
    pub fn new(term_type: &str, cols: u16, rows: u16) -> Self {
        Telnet {
            parse: Parse::Data,
            sb: Vec::new(),
            us: [OptState::default(); 256],
            him: [OptState::default(); 256],
            term_type: term_type.to_string(),
            cols,
            rows,
        }
    }

    /// Opening requests to send after connecting: binary both ways and
    /// suppress-go-ahead. (Servers usually negotiate too; replies to these
    /// are matched against the pending flags, so nothing loops.)
    pub fn start(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for (verb, opt) in [(WILL, OPT_BINARY), (DO, OPT_BINARY), (DO, OPT_SGA)] {
            let st = if verb == WILL {
                &mut self.us
            } else {
                &mut self.him
            };
            st[opt as usize].pending = true;
            out.extend_from_slice(&[IAC, verb, opt]);
        }
        out
    }

    /// Server sends 8-bit data unmodified.
    pub fn server_binary(&self) -> bool {
        self.him[OPT_BINARY as usize].on
    }
    /// We may send 8-bit data unmodified.
    pub fn client_binary(&self) -> bool {
        self.us[OPT_BINARY as usize].on
    }
    /// The server echoes what we type.
    pub fn server_echoes(&self) -> bool {
        self.him[OPT_ECHO as usize].on
    }

    /// Escape application data for the wire: `IAC` is doubled, and outside
    /// binary mode a bare CR becomes CR NUL (RFC 854).
    pub fn encode(&self, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len() + 4);
        let binary = self.client_binary();
        for &b in data {
            out.push(b);
            if b == IAC {
                out.push(IAC);
            } else if b == b'\r' && !binary {
                out.push(0);
            }
        }
        out
    }

    /// Process bytes from the server.
    pub fn decode(&mut self, input: &[u8]) -> Decoded {
        let mut d = Decoded::default();
        for &b in input {
            self.parse = match self.parse {
                Parse::Data | Parse::Cr => {
                    let after_cr = self.parse == Parse::Cr;
                    if b == IAC {
                        Parse::Iac
                    } else if after_cr && b == 0 && !self.server_binary() {
                        Parse::Data // CR NUL: drop the padding
                    } else {
                        d.data.push(b);
                        if b == b'\r' { Parse::Cr } else { Parse::Data }
                    }
                }
                Parse::Iac => match b {
                    IAC => {
                        d.data.push(IAC);
                        Parse::Data
                    }
                    WILL | WONT | DO | DONT => Parse::Verb(b),
                    SB => {
                        self.sb.clear();
                        Parse::Sb
                    }
                    _ => Parse::Data, // NOP, GA, AYT, …: ignored
                },
                Parse::Verb(verb) => {
                    self.negotiate(verb, b, &mut d.reply);
                    Parse::Data
                }
                Parse::Sb => {
                    if b == IAC {
                        Parse::SbIac
                    } else {
                        if self.sb.len() < MAX_SB {
                            self.sb.push(b);
                        }
                        Parse::Sb
                    }
                }
                Parse::SbIac => match b {
                    SE => {
                        self.subnegotiation(&mut d.reply);
                        Parse::Data
                    }
                    IAC => {
                        if self.sb.len() < MAX_SB {
                            self.sb.push(IAC);
                        }
                        Parse::Sb
                    }
                    _ => Parse::Data, // malformed: abandon the subnegotiation
                },
            };
        }
        d
    }

    fn we_accept(opt: u8) -> bool {
        matches!(opt, OPT_BINARY | OPT_SGA | OPT_TTYPE | OPT_NAWS)
    }
    fn they_may(opt: u8) -> bool {
        matches!(opt, OPT_BINARY | OPT_ECHO | OPT_SGA)
    }

    fn negotiate(&mut self, verb: u8, opt: u8, reply: &mut Vec<u8>) {
        let i = opt as usize;
        match verb {
            WILL => {
                let st = &mut self.him[i];
                let was_pending = std::mem::take(&mut st.pending);
                if st.on {
                    return;
                }
                if Self::they_may(opt) {
                    st.on = true;
                    if !was_pending {
                        reply.extend_from_slice(&[IAC, DO, opt]);
                    }
                } else if !was_pending {
                    reply.extend_from_slice(&[IAC, DONT, opt]);
                }
            }
            WONT => {
                let st = &mut self.him[i];
                let was_pending = std::mem::take(&mut st.pending);
                if st.on {
                    st.on = false;
                    if !was_pending {
                        reply.extend_from_slice(&[IAC, DONT, opt]);
                    }
                }
            }
            DO => {
                let st = &mut self.us[i];
                let was_pending = std::mem::take(&mut st.pending);
                if st.on {
                    return;
                }
                if Self::we_accept(opt) {
                    st.on = true;
                    if !was_pending {
                        reply.extend_from_slice(&[IAC, WILL, opt]);
                    }
                    if opt == OPT_NAWS {
                        self.naws(reply);
                    }
                } else if !was_pending {
                    reply.extend_from_slice(&[IAC, WONT, opt]);
                }
            }
            DONT => {
                let st = &mut self.us[i];
                let was_pending = std::mem::take(&mut st.pending);
                if st.on {
                    st.on = false;
                    if !was_pending {
                        reply.extend_from_slice(&[IAC, WONT, opt]);
                    }
                }
            }
            _ => {}
        }
    }

    fn subnegotiation(&mut self, reply: &mut Vec<u8>) {
        if self.sb.as_slice() == [OPT_TTYPE, TTYPE_SEND] && self.us[OPT_TTYPE as usize].on {
            reply.extend_from_slice(&[IAC, SB, OPT_TTYPE, TTYPE_IS]);
            reply.extend(self.term_type.bytes().filter(|&b| b != IAC));
            reply.extend_from_slice(&[IAC, SE]);
        }
    }

    fn naws(&self, reply: &mut Vec<u8>) {
        reply.extend_from_slice(&[IAC, SB, OPT_NAWS]);
        for v in [self.cols, self.rows] {
            for b in v.to_be_bytes() {
                reply.push(b);
                if b == IAC {
                    reply.push(IAC);
                }
            }
        }
        reply.extend_from_slice(&[IAC, SE]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client() -> Telnet {
        Telnet::new("PETSCII", 40, 25)
    }

    #[test]
    fn plain_data_passes_through() {
        let mut t = client();
        let d = t.decode(b"HELLO\x93\x05");
        assert_eq!(d.data, b"HELLO\x93\x05");
        assert!(d.reply.is_empty());
    }

    #[test]
    fn iac_iac_is_a_literal_ff_both_ways() {
        let mut t = client();
        assert_eq!(t.decode(&[b'A', IAC, IAC, b'B']).data, [b'A', 0xFF, b'B']);
        assert_eq!(t.encode(&[0xFF, 0x41, 0xFF]), [IAC, IAC, 0x41, IAC, IAC]);
    }

    #[test]
    fn sequences_split_across_reads() {
        let mut t = client();
        let mut d = t.decode(&[b'X', IAC]);
        assert_eq!(d.data, b"X");
        d = t.decode(&[DO]);
        assert!(d.reply.is_empty());
        d = t.decode(&[OPT_BINARY, b'Y']);
        assert_eq!(d.reply, [IAC, WILL, OPT_BINARY]);
        assert_eq!(d.data, b"Y");
    }

    #[test]
    fn accepted_and_refused_options() {
        let mut t = client();
        let d = t.decode(&[IAC, WILL, OPT_ECHO, IAC, WILL, 99, IAC, DO, 5]);
        assert_eq!(d.reply, [IAC, DO, OPT_ECHO, IAC, DONT, 99, IAC, WONT, 5]);
        assert!(t.server_echoes());
    }

    #[test]
    fn no_reply_when_state_already_matches() {
        let mut t = client();
        t.decode(&[IAC, WILL, OPT_SGA]);
        assert!(t.decode(&[IAC, WILL, OPT_SGA]).reply.is_empty());
        assert!(t.decode(&[IAC, WONT, 77]).reply.is_empty(), "already off");
    }

    #[test]
    fn answers_to_our_requests_are_not_answered() {
        let mut t = client();
        let start = t.start();
        assert_eq!(
            start,
            [IAC, WILL, OPT_BINARY, IAC, DO, OPT_BINARY, IAC, DO, OPT_SGA]
        );
        let d = t.decode(&[
            IAC, DO, OPT_BINARY, IAC, WILL, OPT_BINARY, IAC, WILL, OPT_SGA,
        ]);
        assert!(d.reply.is_empty(), "no loop: {:?}", d.reply);
        assert!(t.client_binary() && t.server_binary());
    }

    #[test]
    fn refused_request_does_not_loop() {
        let mut t = client();
        t.start();
        // server refuses binary in both directions
        let d = t.decode(&[IAC, DONT, OPT_BINARY, IAC, WONT, OPT_BINARY]);
        assert!(d.reply.is_empty());
        assert!(!t.client_binary() && !t.server_binary());
    }

    #[test]
    fn terminal_type_and_window_size() {
        let mut t = client();
        let d = t.decode(&[IAC, DO, OPT_TTYPE, IAC, DO, OPT_NAWS]);
        assert_eq!(
            d.reply,
            [
                IAC, WILL, OPT_TTYPE, IAC, WILL, OPT_NAWS, IAC, SB, OPT_NAWS, 0, 40, 0, 25, IAC, SE
            ]
        );
        let d = t.decode(&[IAC, SB, OPT_TTYPE, 1, IAC, SE]);
        let mut want = vec![IAC, SB, OPT_TTYPE, 0];
        want.extend_from_slice(b"PETSCII");
        want.extend_from_slice(&[IAC, SE]);
        assert_eq!(d.reply, want);
    }

    #[test]
    fn ttype_not_answered_unless_agreed() {
        let mut t = client();
        assert!(t.decode(&[IAC, SB, OPT_TTYPE, 1, IAC, SE]).reply.is_empty());
    }

    #[test]
    fn cr_nul_outside_binary() {
        let mut t = client();
        assert_eq!(t.encode(b"HI\r"), b"HI\r\0");
        assert_eq!(t.decode(b"A\r\0B").data, b"A\rB");
        // once binary is agreed, CR is sent and received unmodified
        t.decode(&[IAC, DO, OPT_BINARY, IAC, WILL, OPT_BINARY]);
        assert_eq!(t.encode(b"HI\r"), b"HI\r");
        assert_eq!(t.decode(b"A\r\0B").data, b"A\r\0B");
    }

    #[test]
    fn other_commands_and_bad_sb_are_dropped() {
        let mut t = client();
        let d = t.decode(&[b'a', IAC, 241, b'b', IAC, SB, 42, 1, 2, IAC, 7, b'c']);
        assert_eq!(d.data, b"abc");
        assert!(d.reply.is_empty());
    }
}
