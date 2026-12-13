/// How the keyboard reaches the voices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayMode {
    /// Up to eight notes at once.
    Poly,
    /// One voice; the newest held note sounds and every new note restarts the envelope.
    Mono,
    /// One voice; a note played while another is held changes pitch without restarting.
    Legato,
    /// All eight voices on one note, spread in pitch.
    Unison,
}

impl PlayMode {
    pub const ALL: [PlayMode; 4] = [PlayMode::Poly, PlayMode::Mono, PlayMode::Legato, PlayMode::Unison];

    pub fn name(self) -> &'static str {
        match self {
            PlayMode::Poly => "poly",
            PlayMode::Mono => "mono",
            PlayMode::Legato => "legato",
            PlayMode::Unison => "unison",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == s)
    }
}

/// Play-mode settings of a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play {
    pub mode: PlayMode,
    /// Glide time in seconds from one note to the next; 0 is off.
    pub portamento: f32,
    /// Pitch-bend range in semitones each way.
    pub bend_range: f32,
    /// Output gain of the sound, 0 to 1.
    pub volume: f32,
    /// Unison width in cents from the lowest voice to the highest.
    pub spread: f32,
}

impl Play {
    pub const MAX_PORTAMENTO: f32 = 2.0;
    pub const MAX_BEND_RANGE: f32 = 24.0;
    pub const MAX_SPREAD: f32 = 100.0;

    /// The same settings with every value in its range.
    pub fn clamped(self) -> Self {
        let f = |x: f32, hi: f32| if x.is_finite() { x.clamp(0.0, hi) } else { 0.0 };
        Play {
            mode: self.mode,
            portamento: f(self.portamento, Self::MAX_PORTAMENTO),
            bend_range: f(self.bend_range, Self::MAX_BEND_RANGE),
            volume: f(self.volume, 1.0),
            spread: f(self.spread, Self::MAX_SPREAD),
        }
    }
}

impl Default for Play {
    fn default() -> Self {
        Play { mode: PlayMode::Poly, portamento: 0.0, bend_range: 2.0, volume: 1.0, spread: 20.0 }
    }
}
