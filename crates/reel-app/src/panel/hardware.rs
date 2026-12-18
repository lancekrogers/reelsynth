//! Keys laid out as on the hardware: the volume knob, the output key, SHIFT with help for the
//! MENU, and TAPE held (or tapped) with the arrows for undo and redo.

use super::model::Model;
use super::types::{Control, Mode};
use reel_core::outs::Layout;
use reel_dsp::mix::MAX_LEVEL;

/// The volume knob: what reaches the speakers, after the master out; mixdowns are not changed.
pub(crate) fn volume(m: &mut Model, steps: i32) {
    let now = m.mixer.mix.volume;
    let next = (now + steps as f32).clamp(0.0, MAX_LEVEL);
    if next == now {
        let end = if steps < 0 { "lowest" } else { "highest" };
        m.status = format!("Volume is already at its {end} ({now:.0})");
        return;
    }
    m.mixer.mix.volume = next;
    m.status = match super::outs::laid(m) {
        Layout::Main => format!("Volume {next:.0} (80 is as mixed; mixdowns are not changed)"),
        Layout::Tracks => format!("Volume {next:.0}, unused: 8 channels send the tracks as on the tape"),
        Layout::MainAndTracks => format!("Volume {next:.0}, main out on 1-2 only; the tracks keep theirs"),
    };
    super::mixer::stored(m);
}

/// The output key: the mixdowns; with SHIFT, the system settings, the controller and the MIDI devices.
pub(crate) fn output(m: &mut Model, shift: bool) {
    if shift {
        super::com::press(m);
    } else {
        super::mixdown::open(m);
    }
}

/// TAPE pressed again in tape mode: the arrows undo and redo until another key.
pub(crate) fn tape_again(m: &mut Model) {
    m.tape.combo = !m.tape.combo;
    m.status = if m.tape.combo {
        "TAPE: << undoes and >> redoes now (or hold TAPE and press them)".into()
    } else {
        "The arrows wind the tape again".into()
    };
}

/// An arrow with TAPE held, or after TAPE was tapped in tape mode: undo or redo. True when it
/// was one; any other key ends a tapped TAPE.
pub(crate) fn combo_arrow(m: &mut Model, c: Control) -> bool {
    let arrow = matches!(c, Control::OctaveDown | Control::OctaveUp);
    if !arrow {
        if c != Control::Mode(Mode::Tape) {
            m.tape.combo = false;
        }
        return false;
    }
    if !(m.tape.combo || m.tape.combo_held) || m.mode != Mode::Tape {
        return false;
    }
    if m.tape.combo_held {
        m.tape.combo = false;
    }
    let redo = c == Control::OctaveUp;
    super::tape_keys::press(m, if redo { Control::Redo } else { Control::Undo }, false);
    true
}
