//! The drawn line: a page of columns played from left to right, the height of the line its
//! pitch. A line that stays level holds its note.

use super::{CHORD, Command, ROOT, Sequencer};

pub const COLUMNS: usize = 64;
/// Heights on the page, a semitone apart.
pub const ROWS: usize = 25;
/// The note at the foot of the page, C3.
pub const LINE_LOW: u8 = 48;
/// How fast the page plays: name and the length of a column in sixteenths. At x1 it lasts two
/// bars.
pub const DIVIDERS: [(&str, f64); 7] =
    [("/4", 2.0), ("/2", 1.0), ("x1", 0.5), ("x2", 0.25), ("x4", 0.125), ("x8", 0.0625), ("x16", 0.03125)];
pub const PLAIN_SPEED: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// The heights that sound in each column, a bit a row, the lowest first.
    pub columns: [u32; COLUMNS],
    /// Index into `DIVIDERS`.
    pub speed: u8,
    /// Beats and octaves marked on the page.
    pub grid: bool,
    pub hold: bool,
}

impl Default for Line {
    fn default() -> Line {
        Line { columns: [0; COLUMNS], speed: PLAIN_SPEED, grid: false, hold: false }
    }
}

impl Sequencer {
    /// One column: notes the line has left end, notes it reaches start, level ones go on. The
    /// page starts afresh each time round. Of more than four heights the highest play.
    pub(super) fn fire_line(&mut self, step: u64, out: &mut impl FnMut(Command)) {
        let at = (step % COLUMNS as u64) as usize;
        if at == 0 {
            self.release_all(out);
        }
        let rows = self.phrase.line.columns[at];
        let mut notes = [0u8; CHORD];
        let mut n = 0;
        for row in (0..ROWS).rev().filter(|r| rows >> r & 1 == 1).take(CHORD) {
            let note = LINE_LOW as i32 + row as i32 + self.root as i32 - ROOT as i32;
            if (0..=127).contains(&note) {
                notes[n] = note as u8;
                n += 1;
            }
        }
        let mut i = 0;
        while i < self.sounding_n {
            let note = self.sounding[i].0;
            if notes[..n].contains(&note) {
                i += 1;
            } else {
                out(Command::NoteOff { note });
                self.sounding[i] = self.sounding[self.sounding_n - 1];
                self.sounding_n -= 1;
            }
        }
        for note in &notes[..n] {
            if !self.sounding[..self.sounding_n].iter().any(|s| s.0 == *note) {
                self.sound(*note, 1.0, out);
            }
        }
        self.show(at as i32);
    }
}
