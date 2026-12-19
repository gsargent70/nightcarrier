//! Modem sounds (CONN-14): what a call sounds like while it's placed. They
//! only go along with the call; nothing waits for them.

use nightcarrier_sound::modem;

use super::*;

/// How far the sounds of placing a call have got.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Dialling {
    /// No call being placed, or its outcome has been heard.
    #[default]
    No,
    /// The dial tone and the number.
    Number,
    Ringing,
}

impl App {
    /// A call is being placed to `entry`.
    pub(super) fn dial_sounds(&mut self, entry: &Entry) {
        if self.config.modem_sounds {
            let number = modem::number(&entry.address, entry.port);
            self.audio.play(Channel::Modem, modem::dial(&number));
            self.dialling = Dialling::Number;
        }
    }

    /// Silence the modem: the call was given up.
    pub(super) fn stop_modem(&mut self) {
        self.audio.stop(Channel::Modem);
        self.dialling = Dialling::No;
    }

    /// Each frame: ring until the board answers or the call fails. A call
    /// that gets through at once still has its number dialled first.
    pub(super) fn step_modem(&mut self, ctx: &egui::Context) {
        if self.dialling == Dialling::No {
            return;
        }
        let outcome = if self.is_connected() || self.windows.prompt.is_some() {
            modem::handshake()
        } else if self.session.is_none() {
            modem::busy()
        } else {
            let left = self.audio.left(Channel::Modem);
            if left <= 0.0 {
                self.audio.play(Channel::Modem, modem::ring());
                self.dialling = Dialling::Ringing;
            }
            let next = self.audio.left(Channel::Modem);
            ctx.request_repaint_after(Duration::from_secs_f32(next));
            return;
        };
        if self.dialling == Dialling::Ringing {
            self.audio.stop(Channel::Modem);
        }
        self.audio.play(Channel::Modem, outcome);
        self.dialling = Dialling::No;
    }
}
