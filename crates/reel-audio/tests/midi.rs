use reel_audio::{MidiEvent, Parser};

fn parse(bytes: &[u8]) -> Vec<MidiEvent> {
    let mut p = Parser::default();
    let mut out = Vec::new();
    p.feed(bytes, |e| out.push(e));
    out
}

#[test]
fn note_on_with_velocity_zero_is_a_note_off() {
    assert_eq!(parse(&[0x90, 60, 0]), vec![MidiEvent::NoteOff { channel: 0, note: 60 }]);
    assert_eq!(parse(&[0x83, 61, 64]), vec![MidiEvent::NoteOff { channel: 3, note: 61 }]);
}

#[test]
fn running_status_and_real_time_bytes_inside_a_message() {
    let got = parse(&[0x91, 60, 0xF8, 100, 62, 90, 0xFE, 64, 0]);
    assert_eq!(
        got,
        vec![
            MidiEvent::Clock,
            MidiEvent::NoteOn { channel: 1, note: 60, velocity: 100 },
            MidiEvent::NoteOn { channel: 1, note: 62, velocity: 90 },
            MidiEvent::NoteOff { channel: 1, note: 64 },
        ]
    );
}

#[test]
fn pitch_bend_and_controllers() {
    let got = parse(&[0xE0, 0x00, 0x40, 0xE0, 0x7F, 0x7F, 0xE0, 0, 0, 0xB0, 1, 99]);
    let MidiEvent::PitchBend { value: centre, .. } = got[0] else { panic!() };
    let MidiEvent::PitchBend { value: top, .. } = got[1] else { panic!() };
    let MidiEvent::PitchBend { value: bottom, .. } = got[2] else { panic!() };
    assert_eq!((centre, top, bottom), (8192, 16383, 0));
    assert_eq!(MidiEvent::bend_amount(centre), 0.0);
    assert_eq!(MidiEvent::bend_amount(top), 1.0);
    assert_eq!(MidiEvent::bend_amount(bottom), -1.0);
    assert_eq!(got[3], MidiEvent::ControlChange { channel: 0, controller: 1, value: 99 });
}

#[test]
fn sysex_and_garbage_never_panic_or_leak_into_notes() {
    assert!(parse(&[0xF0, 1, 2, 3, 0x90, 0xF7]).is_empty());
    assert!(parse(&[1, 2, 3, 0xF7, 60]).is_empty());
    let all: Vec<u8> = (0..=255u8).cycle().take(4096).collect();
    let _ = parse(&all);
}

#[test]
fn clock_start_continue_and_stop_are_their_own_messages() {
    let got = parse(&[0xFA, 0xF8, 0xF8, 0xFC, 0xFB, 0xF9, 0xFD]);
    use MidiEvent::*;
    assert_eq!(got, vec![Start, Clock, Clock, Stop, Continue]);
}

#[test]
fn a_song_position_is_read_whole_and_the_rest_of_its_kind_skipped() {
    let got = parse(&[0x90, 60, 0xF2, 9, 0xF8, 1, 60, 100, 0xF3, 5, 0xF1, 7, 0xC2, 4, 0xD2, 80, 0xA2, 60, 33]);
    use MidiEvent::*;
    assert_eq!(
        got,
        vec![
            Clock,
            SongPosition(137),
            Program { channel: 2, program: 4 },
            Pressure { channel: 2, value: 80 },
            KeyPressure { channel: 2, note: 60, value: 33 },
        ]
    );
}
