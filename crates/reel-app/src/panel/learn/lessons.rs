//! The lessons, as data, in the order of the hardware guide's chapters and in its key names:
//! each step is one plain sentence, the controls it outlines, and the test of the app's state
//! that says it is done.

use super::super::model::Model;
use super::super::tape::track;
use super::super::types::{Chooser, Control, Mode, Overlay};
use super::Mark;

pub type Done = fn(&Model, &Mark) -> bool;

pub struct Step {
    pub say: &'static str,
    pub controls: &'static [Control],
    pub done: Done,
    /// What just happened, shown when the step is done.
    pub then: &'static str,
}

pub struct Lesson {
    /// Its key in the saved progress.
    pub id: &'static str,
    pub name: &'static str,
    /// The guide's chapter it follows.
    pub chapter: &'static str,
    /// The screen the practice starts on.
    pub start: Mode,
    pub steps: &'static [Step],
}

impl Step {
    /// The sentence, with the encoders' colours named as the look paints them.
    pub fn said(&self) -> String {
        let h = super::super::types::Hue::ALL;
        self.say.replace("{1}", h[1].name()).replace("{2}", h[2].name())
    }
}

const fn s(say: &'static str, controls: &'static [Control], done: Done, then: &'static str) -> Step {
    Step { say, controls, done, then }
}

fn takes(m: &Model, t: usize) -> usize {
    m.tape.tape.tracks[t].takes.len()
}

fn all_takes(m: &Model) -> usize {
    (0..4).map(|t| takes(m, t)).sum()
}

fn notes(m: &Model, k: &Mark, n: u32) -> bool {
    m.learn.notes >= k.notes + n
}

fn stopped_at_start(m: &Model) -> bool {
    !m.tape.live.rolling() && m.tape.live.head < 2000.0
}

const RECORD: Step = s(
    "Record a few notes on track 1: REC, then PLAY, play some keys, then STOP",
    &[Control::Rec, Control::Play, Control::Stop],
    |m, _| takes(m, 0) > 0 && m.tape.live.recording.is_none() && !m.tape.writing(),
    "Track 1 holds a take",
);

const TO_START: Step = s(
    "Press STOP, then << to go back to the start of the tape",
    &[Control::Stop, Control::OctaveDown],
    |m, _| stopped_at_start(m),
    "The head is at the start",
);

const PLAY_SHAPE: &[Step] = &[
    s(
        "Press SYNTH: the keyboard now plays the synth",
        &[Control::Mode(Mode::Synth)],
        |m, _| m.mode == Mode::Synth,
        "Synth mode",
    ),
    s("Play a few keys on the keyboard", &[], |m, k| notes(m, k, 3), "That is sound 1"),
    s(
        "Turn the blue encoder and play again: the sound changes",
        &[Control::Encoder(0)],
        |m, k| m.sound().params[0] != k.sound.params[0],
        "Blue changed the sound",
    ),
    s(
        "Turn {1}, {2} and orange: each changes the control in its colour",
        &[Control::Encoder(1), Control::Encoder(2), Control::Encoder(3)],
        |m, k| (1..4).all(|i| m.sound().params[i] != k.sound.params[i]),
        "All four encoders shape the engine",
    ),
    s(
        "Press T2 for the envelope, then turn blue: the attack",
        &[Control::T(1), Control::Encoder(0)],
        |m, k| m.page() == 1 && m.sound().env != k.sound.env,
        "The envelope changed",
    ),
];

const CHOOSE: &[Step] = &[
    s("Press key 2 to load another sound", &[Control::Sound(1)], |m, _| m.bank().selected() == 1, "Sound 2"),
    s(
        "Press SHIFT, then key 3: the list of sounds for key 3 opens",
        &[Control::Shift, Control::Sound(2)],
        |m, _| matches!(m.overlay, Some(Overlay::Choose { what: Chooser::Sound { .. } | Chooser::Kit { .. }, .. })),
        "The sound list",
    ),
    s(
        "Turn blue to another engine, or {1} to another sound, then press key 3 again to load it",
        &[Control::Encoder(0), Control::Sound(2)],
        |m, _| m.overlay.is_none() && m.bank().selected() == 2,
        "Key 3 holds it now",
    ),
    s(
        "Press SHIFT, then T1: the list of engines opens",
        &[Control::Shift, Control::T(0)],
        |m, _| matches!(m.overlay, Some(Overlay::Choose { what: Chooser::Engine, .. })),
        "The engines",
    ),
    s(
        "Turn blue to another engine and press T1 to use it",
        &[Control::Encoder(0), Control::T(0)],
        |m, k| m.overlay.is_none() && m.sound().engine != k.sound.engine,
        "A new engine; the envelope, effect and modulator stayed",
    ),
    s("Play a few keys to hear it", &[], |m, k| notes(m, k, 2), "That is the new engine"),
];

const FIRST_TRACK: &[Step] = &[
    s("Press TAPE", &[Control::Mode(Mode::Tape)], |m, _| m.mode == Mode::Tape, "Tape mode: four tracks"),
    s("Press T1 to pick track 1", &[Control::T(0)], |m, k| k.used(Control::T(0)) && track(m) == 0, "Track 1"),
    s(
        "Press REC: track 1 is armed",
        &[Control::Rec],
        |m, _| m.tape.live.armed.is_some_and(|a| a.0 == 0) || m.tape.live.recording == Some(0),
        "Armed",
    ),
    s(
        "Press PLAY: four clicks count in, then play some keys",
        &[Control::Play],
        |m, k| m.tape.live.recording == Some(0) && notes(m, k, 2),
        "Recording",
    ),
    s("Press STOP when you are done", &[Control::Stop], |m, k| takes(m, 0) > k.takes[0], "Your first take"),
    TO_START,
    s("Press PLAY to listen", &[Control::Play], |m, _| m.tape.live.rolling(), "Playing it back"),
];

const SECOND_TRACK: &[Step] = &[
    RECORD,
    TO_START,
    s("Press T2 to pick track 2", &[Control::T(1)], |m, _| track(m) == 1, "Track 2"),
    s(
        "Press REC, then PLAY, and play along with track 1",
        &[Control::Rec, Control::Play],
        |m, k| m.tape.live.recording == Some(1) && notes(m, k, 2),
        "Recording track 2 while track 1 plays",
    ),
    s("Press STOP", &[Control::Stop], |m, _| takes(m, 1) > 0, "Two tracks"),
];

const TRICKS: &[Step] = &[
    RECORD,
    TO_START,
    s("Press PLAY", &[Control::Play], |m, _| m.tape.live.rolling(), "Playing"),
    s(
        "Turn the {2} encoder: the tape runs slower or faster",
        &[Control::Encoder(2)],
        |m, k| (m.tape.speed - k.speed).abs() > 1e-6,
        "Tape speed",
    ),
    s("Press key 5: the tape plays backwards", &[Control::Sound(4)], |m, _| m.tape.live.trick_reverse, "Backwards"),
    s("Press key 5 again to play forwards", &[Control::Sound(4)], |m, _| !m.tape.live.trick_reverse, "Forwards"),
    s(
        "Press key 1 for loop in, then key 2 a moment later for loop out",
        &[Control::Sound(0), Control::Sound(1)],
        |m, k| m.tape.live.loop_out.is_some() && m.tape.live.loop_out != k.loop_out,
        "A loop is marked",
    ),
    s("Press key 3: the tape loops between them", &[Control::Sound(2)], |m, _| m.tape.live.looping, "Looping"),
    s("Press STOP", &[Control::Stop], |m, _| !m.tape.live.rolling(), "Stopped"),
];

const EDITS: &[Step] = &[
    RECORD,
    TO_START,
    s(
        "Turn blue a little so the head is inside the take",
        &[Control::Encoder(0)],
        |m, _| {
            let h = m.tape.live.head as i64;
            m.tape.tape.tracks[0].takes.iter().any(|t| t.start + 2000 < h && h + 2000 < t.end())
        },
        "The head is in the take",
    ),
    s("Press SPLIT: the take is cut in two at the head", &[Control::Split], |m, k| all_takes(m) > k.all, "Two takes"),
    s(
        "Press LIFT: the take under the head comes off the tape",
        &[Control::Lift],
        |m, k| all_takes(m) < k.all && m.tape.tape.lifted().is_some(),
        "Lifted, and kept to drop",
    ),
    s(
        "Turn blue to move the head, then press DROP to put it there",
        &[Control::Encoder(0), Control::Drop],
        |m, k| all_takes(m) > k.all,
        "Dropped",
    ),
    s(
        "Press TAPE, then << to undo the drop",
        &[Control::Mode(Mode::Tape), Control::OctaveDown],
        |m, k| all_takes(m) < k.all,
        "Undone; >> would redo it",
    ),
];

const MIXER: &[Step] = &[
    RECORD,
    TO_START,
    s("Press MIXER", &[Control::Mode(Mode::Mixer)], |m, _| m.mode == Mode::Mixer, "The mixer"),
    s(
        "Press PLAY, then turn blue: track 1 gets quieter or louder",
        &[Control::Play, Control::Encoder(0)],
        |m, k| m.mixer.mix.tracks[0].level != k.mix.tracks[0].level,
        "Track 1's level",
    ),
    s(
        "Press SHIFT, then T1: track 1 is muted",
        &[Control::Shift, Control::T(0)],
        |m, _| m.mixer.mix.tracks[0].mute,
        "Muted",
    ),
    s(
        "Press SHIFT, then T1 again to bring it back",
        &[Control::Shift, Control::T(0)],
        |m, _| !m.mixer.mix.tracks[0].mute,
        "Back",
    ),
    s(
        "Press T4 for the master out and turn {2} for drive",
        &[Control::T(3), Control::Encoder(2)],
        |m, k| m.mixer.mix.out.drive != k.mix.out.drive,
        "The whole mix is driven",
    ),
    s("Press STOP", &[Control::Stop], |m, _| !m.tape.live.rolling(), "Stopped"),
];

const MIXDOWN: &[Step] = &[
    RECORD,
    TO_START,
    s(
        "Press the output key (studio look: MENU, then Mixdowns)",
        &[Control::Output, Control::Menu],
        |m, _| matches!(m.overlay, Some(Overlay::Mixdown { .. })),
        "The mixdowns",
    ),
    s("Tap \"Record mixdown 1\": what you hear from now is recorded", &[], |m, _| m.mixdown.recording, "Mixing down"),
    s(
        "Press PLAY: the tape goes into the mixdown",
        &[Control::Play],
        |m, _| m.mixdown.recording && m.tape.live.rolling(),
        "The tape plays",
    ),
    s(
        "After a moment press the output key again and tap \"Stop recording mixdown 1\"",
        &[Control::Output, Control::Menu],
        |m, _| !m.mixdown.recording && !m.mixdown.storing && super::super::mixdown::stored(m, 0).is_some(),
        "Mixdown 1 is kept",
    ),
    s(
        "Tap \"Export mixdown 1 as a WAV file\", then \"Export here\"",
        &[],
        |m, k| m.last_export.len() > k.exports,
        "A WAV file you can share",
    ),
];

pub static LESSONS: [Lesson; 8] = [
    Lesson { id: "play", name: "Play a sound and shape it", chapter: "Synth", start: Mode::Tape, steps: PLAY_SHAPE },
    Lesson {
        id: "choose",
        name: "Choose another sound and engine",
        chapter: "Synth",
        start: Mode::Synth,
        steps: CHOOSE,
    },
    Lesson { id: "first-track", name: "Record a first track", chapter: "Tape", start: Mode::Synth, steps: FIRST_TRACK },
    Lesson { id: "second-track", name: "Add a second track", chapter: "Tape", start: Mode::Tape, steps: SECOND_TRACK },
    Lesson {
        id: "tricks",
        name: "Tape tricks: speed, reverse, loop",
        chapter: "Tape",
        start: Mode::Tape,
        steps: TRICKS,
    },
    Lesson { id: "edits", name: "Lift, drop and split", chapter: "Tape", start: Mode::Tape, steps: EDITS },
    Lesson { id: "mixer", name: "The mixer and master", chapter: "Mixer", start: Mode::Tape, steps: MIXER },
    Lesson { id: "mixdown", name: "Mix down and export", chapter: "Output", start: Mode::Tape, steps: MIXDOWN },
];
