//! "What is this?": with help on, a press of any control says what it does instead of doing
//! it, alone or with SHIFT, in the mode the panel is in.

use super::super::types::{Control, Mode, VOLUME};

/// What `c` does when pressed in `mode`, with SHIFT on or not: its name and its job.
pub fn explain(c: Control, shift: bool, mode: Mode) -> (String, String) {
    let name = if shift { format!("SHIFT + {}", c.label()) } else { c.label() };
    let job = if shift { shifted(c, mode) } else { plain(c, mode) };
    (name, job.to_string())
}

fn plain(c: Control, mode: Mode) -> &'static str {
    let sounds = mode.has_sounds();
    match c {
        Control::Mode(Mode::Synth) => {
            "synth mode: the keys play the eight synth sounds; T1 to T4 show engine, envelope, effect and modulator"
        }
        Control::Mode(Mode::Drum) => {
            "drum mode: the keys play drum sounds; T1 to T4 show engine, envelope, effect and modulator"
        }
        Control::Mode(Mode::Tape) if mode == Mode::Tape => {
            "in tape mode, pressed again: the arrows then undo (<<) and redo (>>)"
        }
        Control::Mode(Mode::Tape) => {
            "tape mode: T1 to T4 pick a track, keys 1 to 8 are the tape tricks, the encoders scrub, loop, speed and record level"
        }
        Control::Mode(Mode::Mixer) => {
            "the mixer: the four encoders set the track levels; T2 EQ, T3 master effect, T4 master out"
        }
        Control::T(0) if sounds => {
            "the engine screen: the four encoders shape the sound's engine; this is where a sound starts"
        }
        Control::T(1) if sounds => {
            "the envelope: attack, decay, sustain and release, how a note starts and fades; the hit shaper on the drum sampler, a tuner on the input processor"
        }
        Control::T(2) if sounds => "the effect screen; pressed again it switches the effect on and off",
        Control::T(3) if sounds => "the modulator screen; pressed again it switches the modulator on and off",
        Control::T(_) if mode == Mode::Tape => {
            "picks this track: REC records on it and lift, drop and split work on it"
        }
        Control::T(0) => "the mixer: track levels on the four encoders",
        Control::T(1) => "the EQ: low, mid and high for the whole mix",
        Control::T(2) => "the master effect, on the whole mix",
        Control::T(_) => "master out: left and right volume, drive and release",
        Control::Sound(_) if sounds => "loads this sound slot; hold it two seconds to save the sound",
        Control::Sound(0) => "loop in: marks where a loop starts, at the head",
        Control::Sound(1) => "loop out: marks where the loop ends, at the head",
        Control::Sound(2) => "loop on and off between loop in and loop out",
        Control::Sound(3) => "break: held, the tape runs on silently and comes back in time; tapped, it stays",
        Control::Sound(4) => "reverse: the tape plays backwards until pressed again",
        Control::Sound(_) => "not built yet in tape and mixer mode (chop and the two memories)",
        Control::Shift => "SHIFT: held, or tapped before another control, gives that control its second job",
        Control::Menu => "MENU: every task in words, and LEARN at the top",
        Control::Help => "help: names every key; while it is on, a press says what a control does, as now",
        Control::OctaveDown if mode == Mode::Tape => "rewind; after STOP it goes to the start",
        Control::OctaveUp if mode == Mode::Tape => "fast forward; after STOP it goes to the end of the last take",
        Control::OctaveDown => "the keyboard an octave down",
        Control::OctaveUp => "the keyboard an octave up",
        Control::Encoder(VOLUME) => "the volume of what reaches the speakers; mixdowns are made before it",
        Control::Encoder(_) => {
            "turn it to change the value in its colour on the display; a tap confirms a list, zooms, or steps a modulator's shape or value"
        }
        Control::Back => "closes what is open: a list, MENU or help",
        Control::Rec => {
            "record: arms the track (PLAY then counts in and records); held with PLAY or a key it records at once"
        }
        Control::Play => "plays the tape; with a track armed, records on it",
        Control::Stop => "stops the tape; then << goes to the start and >> to the end",
        Control::Lift => "lifts the take under the head off the tape, to drop it elsewhere",
        Control::Drop => "drops the last lifted take at the head",
        Control::Split => "cuts the take under the head in two",
        Control::ToStart => "goes to the start of the tape",
        Control::ToEnd => "goes to the end of the last take",
        Control::Undo => "undoes the last tape edit",
        Control::Redo => "does the undone edit again",
        Control::Sample => {
            "the input: sample a sound into the sampler; on the input processor and the vocoder, choose the input, turn it on or off"
        }
        Control::Tempo => "the tempo screen: BPM on blue, the metronome on orange",
        Control::Seq => "starts and stops the sequencer",
        Control::Output => "the mixdowns: record what you hear, play it, export it",
    }
}

fn shifted(c: Control, mode: Mode) -> &'static str {
    let sounds = mode.has_sounds();
    match c {
        Control::Mode(Mode::Synth) | Control::Mode(Mode::Drum) => "reverts the sound to its last save",
        Control::Mode(Mode::Tape) => "the tapes: load, make, rename or erase a tape, and its style",
        Control::Mode(Mode::Mixer) => "the sound path: every level from the keys to the speakers",
        Control::T(0) if sounds => "the engine list: blue picks, T1 uses it; the envelope and the rest stay",
        Control::T(1) if sounds => "the play settings: play mode, portamento, bend range, volume",
        Control::T(2) if sounds => "the effect list: blue picks, T3 uses it",
        Control::T(3) if sounds => "the modulator list: blue picks, T4 uses it",
        Control::T(_) if mode == Mode::Tape => "nothing in tape mode",
        Control::T(_) => "mutes or unmutes this track",
        Control::Sound(_) if mode == Mode::Drum => {
            "the kits for this key: the first encoder picks the engine, the second the kit, the key again loads it"
        }
        Control::Sound(_) if sounds => "the list of sounds for this key: blue picks, the key again loads it",
        Control::Sound(_) => "the same as without SHIFT",
        Control::Shift => "releases SHIFT",
        Control::Menu => "opens MENU, as without SHIFT",
        Control::Help => "opens MENU, where every task is in words",
        Control::OctaveDown | Control::OctaveUp if mode == Mode::Tape => "moves the loop by its own length",
        Control::OctaveDown | Control::OctaveUp => "the same as without SHIFT",
        Control::Encoder(VOLUME) => "the volume, in finer steps",
        Control::Encoder(_) => "turns the second value of its colour, or the same one finer",
        Control::Back => "closes what is open",
        Control::Rec => "arms the track; PLAY then counts in and records",
        Control::Play => "plays the tape backwards",
        Control::Stop => "the same as without SHIFT",
        Control::Lift => "lifts every track within the loop, or under the head",
        Control::Drop => "drops as without SHIFT",
        Control::Split => "joins the take under the head with the next one",
        Control::ToStart | Control::ToEnd => "the same as without SHIFT",
        Control::Undo | Control::Redo => "the same as without SHIFT",
        Control::Sample => {
            "loads a WAV file into the sampler; on the input processor, the vocoder and a follower of the input, the input's screen"
        }
        Control::Tempo => "the same as without SHIFT",
        Control::Seq => "the sequencer list: choose which one plays",
        Control::Output => "the settings: sound output, MIDI, input and more",
    }
}
