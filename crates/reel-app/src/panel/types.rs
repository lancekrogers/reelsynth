/// The four main modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mode {
    Synth,
    Drum,
    Tape,
    Mixer,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Synth, Mode::Drum, Mode::Tape, Mode::Mixer];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Synth => "synth",
            Mode::Drum => "drum",
            Mode::Tape => "tape",
            Mode::Mixer => "mixer",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Synth => "SYNTH",
            Mode::Drum => "DRUM",
            Mode::Tape => "TAPE",
            Mode::Mixer => "MIXER",
        }
    }

    pub fn from_name(s: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.name() == s)
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// Synth and drum mode play their own sounds.
    pub fn has_sounds(self) -> bool {
        matches!(self, Mode::Synth | Mode::Drum)
    }

    /// What T1-T4 open in this mode.
    pub fn pages(self) -> [&'static str; 4] {
        match self {
            Mode::Synth | Mode::Drum => ["engine", "envelope", "effect", "modulator"],
            Mode::Tape => ["track 1", "track 2", "track 3", "track 4"],
            Mode::Mixer => ["mixer", "EQ", "master effect", "master out"],
        }
    }
}

thread_local! {
    static HARDWARE_NAMES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Encoder colours are named as the hardware layout paints them, for this thread's model.
pub fn hardware_names(on: bool) {
    HARDWARE_NAMES.with(|h| h.set(on));
}

/// The colour role of each encoder, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hue {
    Blue,
    Green,
    Violet,
    Orange,
}

impl Hue {
    pub const ALL: [Hue; 4] = [Hue::Blue, Hue::Green, Hue::Violet, Hue::Orange];

    pub fn name(self) -> &'static str {
        #[cfg(not(feature = "release"))]
        if HARDWARE_NAMES.with(|h| h.get()) {
            return match self {
                Hue::Blue => "blue",
                Hue::Green => "ochre",
                Hue::Violet => "gray",
                Hue::Orange => "orange",
            };
        }
        match self {
            Hue::Blue => "blue",
            Hue::Green => "green",
            Hue::Violet => "violet",
            Hue::Orange => "orange",
        }
    }
}

/// A key, button or encoder on the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Mode(Mode),
    /// T1-T4, 0-based.
    T(usize),
    Shift,
    Menu,
    Help,
    /// Sound keys 1-8, 0-based.
    Sound(usize),
    OctaveDown,
    OctaveUp,
    /// Pressing encoder 0-3: confirm.
    Encoder(usize),
    /// Close what is open (a list, the MENU, help).
    Back,
    Rec,
    Play,
    Stop,
    Lift,
    Drop,
    Split,
    /// Jump to the start of the tape (STOP then <<, or Home).
    ToStart,
    /// Jump to the end of the last take (STOP then >>, or End).
    ToEnd,
    Undo,
    Redo,
    /// Opens sampling: record or load a sound for the sampler.
    Sample,
    Tempo,
    /// Starts and stops the sequencer.
    Seq,
    /// The output key: mixdowns; with SHIFT, system settings, MIDI controller and devices.
    Output,
}

/// The encoder number the volume knob turns as.
pub const VOLUME: usize = 4;

/// How the panel looks and where its keys sit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skin {
    #[cfg(not(feature = "release"))]
    Device,
    Studio,
}

impl Skin {
    #[cfg(not(feature = "release"))]
    pub const ALL: &[Skin] = &[Skin::Device, Skin::Studio];
    #[cfg(feature = "release")]
    pub const ALL: &[Skin] = &[Skin::Studio];
    #[cfg(not(feature = "release"))]
    pub const DEFAULT: Skin = Skin::Device;
    #[cfg(feature = "release")]
    pub const DEFAULT: Skin = Skin::Studio;

    pub fn id(self) -> &'static str {
        match self {
            #[cfg(not(feature = "release"))]
            Skin::Device => "hardware",
            Skin::Studio => "studio",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            #[cfg(not(feature = "release"))]
            Skin::Device => "Hardware layout (white keys on a grid)",
            Skin::Studio => "Studio (dark, labelled buttons)",
        }
    }

    pub fn from_id(s: &str) -> Option<Skin> {
        Skin::ALL.iter().copied().find(|k| k.id() == s)
    }

    /// More than one look to choose from.
    pub fn choice() -> bool {
        Skin::ALL.len() > 1
    }
}

/// The transport and edit buttons, in their row's order.
pub const TRANSPORT: [Control; 6] =
    [Control::Rec, Control::Play, Control::Stop, Control::Lift, Control::Drop, Control::Split];
/// The sampling, tempo and sequencer buttons, beside the transport.
pub const EXTRA: [Control; 3] = [Control::Sample, Control::Tempo, Control::Seq];

impl Control {
    /// Every control, for tests that walk them all.
    pub fn all() -> Vec<Control> {
        let mut v: Vec<Control> = Mode::ALL.iter().map(|m| Control::Mode(*m)).collect();
        v.extend((0..4).map(Control::T));
        v.extend([Control::Shift, Control::Menu, Control::Help, Control::OctaveDown, Control::OctaveUp, Control::Back]);
        v.extend((0..8).map(Control::Sound));
        v.extend((0..4).map(Control::Encoder));
        v.extend(TRANSPORT);
        v.extend(EXTRA);
        v.extend([Control::ToStart, Control::ToEnd, Control::Undo, Control::Redo, Control::Output]);
        v
    }

    /// The name on the panel.
    pub fn label(self) -> String {
        match self {
            Control::Mode(m) => m.label().into(),
            Control::T(i) => format!("T{}", i + 1),
            Control::Shift => "SHIFT".into(),
            Control::Menu => "MENU".into(),
            Control::Help => "?".into(),
            Control::Sound(i) => format!("{}", i + 1),
            Control::OctaveDown => "OCT -".into(),
            Control::OctaveUp => "OCT +".into(),
            Control::Encoder(VOLUME) => "volume knob".into(),
            Control::Encoder(i) => format!("{} encoder", Hue::ALL[i.min(3)].name()),
            Control::Back => "BACK".into(),
            Control::Rec => "REC".into(),
            Control::Play => "PLAY".into(),
            Control::Stop => "STOP".into(),
            Control::Lift => "LIFT".into(),
            Control::Drop => "DROP".into(),
            Control::Split => "SPLIT".into(),
            Control::ToStart => "to start".into(),
            Control::ToEnd => "to end".into(),
            Control::Undo => "undo".into(),
            Control::Redo => "redo".into(),
            Control::Sample => "SAMPLE".into(),
            Control::Tempo => "TEMPO".into(),
            Control::Seq => "SEQ".into(),
            Control::Output => "OUT".into(),
        }
    }
}

/// Which hand, mouse, key or device plays or holds something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Touch(u64),
    Mouse,
    Key(u32),
    Midi,
}

/// A list on screen: the MENU sheet, a chooser or the settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAction {
    /// The highlight moves by whole rows, positive down.
    Move(i32),
    /// The highlighted row's value steps (Left/Right).
    Change(i32),
    /// Row `i` touched: highlighted, or used when it already is (MENU rows are used at once).
    Tap(usize),
    /// The highlighted row used (Enter).
    Activate,
}

/// What the hands did, as the panel model takes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Press(Control),
    Release(Control),
    /// An encoder turned by whole steps, up positive.
    Turn {
        encoder: usize,
        steps: i32,
    },
    /// A key of the keyboard strip or the computer keyboard: `key` semitones above the C at the
    /// left of the strip. `position` is where on the key it was touched, 0 top to 1 bottom, if
    /// known.
    KeyDown {
        key: i32,
        source: Source,
        position: Option<f32>,
    },
    KeyUp {
        source: Source,
    },
    /// A key slid onto another key without lifting.
    KeySlide {
        key: i32,
        source: Source,
        position: Option<f32>,
    },
    Row(RowAction),
    /// A tap or drag on the tape picture: which lane, and how far across, 0 to 1.
    /// A tap on step `0` to `15` of the step grid's picture.
    SeqTap(usize),
    TapeTouch {
        lane: usize,
        at: f32,
        /// The touch begins here; later ones drag.
        first: bool,
    },
    /// Text typed while a name is being edited, or Backspace (`\u{8}`), Enter (`\n`) or
    /// Escape (`\u{1b}`).
    Type(char),
    /// The clock in seconds.
    Tick(f64),
    /// A LEARN button or key.
    Learn(super::learn::Nav),
}

/// A chooser over the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chooser {
    Engine,
    /// A whole sound for slot `slot`.
    Sound {
        slot: usize,
    },
    /// A drum kit for slot `slot`, by engine.
    Kit {
        slot: usize,
    },
    Effect,
    Modulator,
    Sequencer,
}

/// What covers the screen, if anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    Menu {
        sel: usize,
    },
    Choose {
        what: Chooser,
        sel: usize,
    },
    Settings {
        sel: usize,
    },
    Mixdown {
        sel: usize,
    },
    Export {
        sel: usize,
    },
    Tapes {
        sel: usize,
    },
    /// WAV files to load into the sampler.
    Files {
        sel: usize,
    },
    /// The lessons.
    Lessons {
        sel: usize,
    },
}
