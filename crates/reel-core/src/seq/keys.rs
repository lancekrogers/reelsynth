//! Keys given to the sequencer: they transpose the note loop and the grid (or step the note
//! loop by hand), are the notes of the arpeggiator, are kept on by the note latch, start the
//! paired loops and drop into the bouncing notes' container.

use super::{ARP_KEYS, ARP_MAX};
use super::{ArpOrder, ArpTrigger, Command, LATCHED, Latch, Ordering, SeqKind, Sequencer, arp_notes};

impl Sequencer {
    /// A key pressed or let go while the sequencer takes the keys.
    pub fn key(&mut self, note: u8, velocity: f32, down: bool, out: &mut impl FnMut(Command)) {
        let was_held = self.held_n;
        if down {
            if self.held_n < self.held.len() && !self.held[..self.held_n].contains(&note) {
                self.held[self.held_n] = note;
                self.held_n += 1;
            }
        } else if let Some(i) = self.held[..self.held_n].iter().position(|n| *n == note) {
            self.held.copy_within(i + 1..self.held_n, i);
            self.held_n -= 1;
        }
        match self.phrase.kind {
            SeqKind::Arp => self.arp_key(note, velocity, down, was_held == 0, out),
            SeqKind::Latch => self.latch_key(note, velocity, down, out),
            SeqKind::Pairs => self.pairs_key(note, down, out),
            SeqKind::Bounce if down => self.drop_note(note, velocity, out),
            SeqKind::Bounce => {}
            SeqKind::NoteLoop if self.phrase.manual => self.manual_key(note, down, out),
            _ => self.transpose_key(note, down, out),
        }
    }

    fn transpose_key(&mut self, note: u8, down: bool, out: &mut impl FnMut(Command)) {
        if down {
            self.root = note;
            self.stop_pending = false;
            if !self.playing {
                self.begin(out);
            }
        } else if self.held_n > 0 {
            self.root = self.held[self.held_n - 1];
        } else if self.playing && !self.latched && !self.phrase.holds() {
            self.stop_pending = true;
        }
    }

    /// Each key pressed plays the next note of the loop from that key until it is let go; the
    /// place in the loop is kept between keys.
    fn manual_key(&mut self, note: u8, down: bool, out: &mut impl FnMut(Command)) {
        if down {
            if !self.playing {
                self.reset(out);
            }
            self.release_all(out);
            self.root = note;
            self.stop_pending = false;
            self.fire(out);
        } else if self.held_n == 0 {
            self.release_all(out);
        }
    }

    fn arp_key(&mut self, note: u8, velocity: f32, down: bool, first: bool, out: &mut impl FnMut(Command)) {
        let a = self.phrase.arp;
        if !down {
            if !a.hold {
                if let Some(i) = self.keys[..self.keys_n].iter().position(|k| *k == note) {
                    self.keys.copy_within(i + 1..self.keys_n, i);
                    self.keys_n -= 1;
                }
                self.publish_keys();
                if self.held_n == 0 && self.playing {
                    self.stop_pending = true;
                }
            }
            return;
        }
        if first {
            self.keys_n = 0;
        }
        if self.keys_n < ARP_KEYS && !self.keys[..self.keys_n].contains(&note) {
            self.keys[self.keys_n] = note;
            self.keys_n += 1;
        }
        self.publish_keys();
        self.velocity = velocity.max(0.05);
        self.stop_pending = false;
        match a.trigger {
            ArpTrigger::KeySteps => {
                if !self.playing {
                    self.reset(out);
                }
                self.fire(out);
            }
            ArpTrigger::EachKey => self.reset(out),
            ArpTrigger::Once | ArpTrigger::NewChord if first => self.reset(out),
            _ if !self.playing => self.reset(out),
            _ => {}
        }
    }

    /// Hold went off: only the keys still down go on playing.
    pub(super) fn drop_keys_let_go(&mut self) {
        let mut n = 0;
        for i in 0..self.keys_n {
            if self.holds(self.keys[i]) {
                self.keys[n] = self.keys[i];
                n += 1;
            }
        }
        self.keys_n = n;
        self.publish_keys();
    }

    /// One step of the arpeggiator: its next note, a rest, or every key together.
    pub(super) fn fire_arp(&mut self, step: u64, out: &mut impl FnMut(Command)) {
        let a = self.phrase.arp;
        let timed = a.trigger != ArpTrigger::KeySteps;
        if timed && a.gaps.hits(step) {
            match a.gaps {
                super::Gaps::Rest(_) => return,
                _ => self.pos += 1,
            }
        }
        let mut seq = [0u8; ARP_MAX];
        let n = arp_notes(&self.keys[..self.keys_n], &a, &mut seq);
        if n == 0 {
            return;
        }
        let cycle = if a.order == ArpOrder::Chord { a.octaves.clamp(1, 4) as usize } else { n };
        if a.trigger == ArpTrigger::Once && self.pos >= cycle {
            self.once_done = true;
            return;
        }
        let velocity = self.velocity;
        let shown = match a.order {
            ArpOrder::Chord => {
                let up = 12 * (self.pos % cycle) as u8;
                for k in 0..self.keys_n {
                    let note = self.keys[k].saturating_add(up);
                    if note <= 127 {
                        self.sound(note, velocity, out);
                    }
                }
                self.keys[0].saturating_add(up)
            }
            ArpOrder::Random => {
                let note = seq[self.random() as usize % n];
                self.sound(note, velocity, out);
                note
            }
            _ => {
                let note = seq[self.pos % n];
                self.sound(note, velocity, out);
                note
            }
        };
        if let Some(s) = &self.shared {
            s.place.store((self.pos % cycle) as i32, Ordering::Relaxed);
        }
        self.pos += 1;
        self.show(shown as i32);
    }

    fn latch_key(&mut self, note: u8, velocity: f32, down: bool, out: &mut impl FnMut(Command)) {
        let l = self.phrase.latch;
        if !down {
            if !l.hold && self.held_n == 0 {
                self.unpin_all(out);
            }
            self.publish_keys();
            return;
        }
        self.velocity = velocity.max(0.05);
        let at = self.pinned[..self.pinned_n].iter().position(|p| p.0 == note);
        if let Some(i) = at {
            if l.hold {
                self.unpin(i, out);
            }
        } else {
            if l.mono {
                self.unpin_all(out);
            }
            if self.pinned_n < LATCHED {
                let sounds = (note as i32 + l.transpose as i32).clamp(0, 127) as u8;
                out(Command::NoteOn { note: sounds, velocity: self.velocity });
                self.pinned[self.pinned_n] = (note, sounds);
                self.pinned_n += 1;
            }
        }
        self.publish_keys();
    }

    fn unpin(&mut self, i: usize, out: &mut impl FnMut(Command)) {
        out(Command::NoteOff { note: self.pinned[i].1 });
        self.pinned.copy_within(i + 1..self.pinned_n, i);
        self.pinned_n -= 1;
    }

    pub(super) fn unpin_all(&mut self, out: &mut impl FnMut(Command)) {
        for (_, sounds) in &self.pinned[..self.pinned_n] {
            out(Command::NoteOff { note: *sounds });
        }
        self.pinned_n = 0;
        self.playing &= self.phrase.kind != SeqKind::Latch;
    }

    /// Lets go of every latched note.
    pub fn clear(&mut self, out: &mut impl FnMut(Command)) {
        self.unpin_all(out);
        self.publish_keys();
    }

    /// The latch's settings changed: a new transposition moves the notes held, and one voice
    /// keeps only the newest.
    pub(super) fn relatch(&mut self, old: Latch, out: &mut impl FnMut(Command)) {
        let l = self.phrase.latch;
        if l.mono && self.pinned_n > 1 {
            let last = self.pinned[self.pinned_n - 1];
            self.pinned_n -= 1;
            self.unpin_all(out);
            self.pinned[0] = last;
            self.pinned_n = 1;
        }
        if l.transpose != old.transpose {
            for i in 0..self.pinned_n {
                let (key, was) = self.pinned[i];
                let now = (key as i32 + l.transpose as i32).clamp(0, 127) as u8;
                out(Command::NoteOff { note: was });
                out(Command::NoteOn { note: now, velocity: self.velocity });
                self.pinned[i].1 = now;
            }
        }
        if !l.hold && old.hold && self.held_n == 0 {
            self.unpin_all(out);
        }
        self.publish_keys();
    }

    /// Tells the panel the keys the arpeggiator plays from, the notes latched, the keys of the
    /// loops playing or the balls' notes.
    pub(super) fn publish_keys(&mut self) {
        let latch = self.phrase.kind == SeqKind::Latch;
        if latch {
            self.playing = self.pinned_n > 0;
        }
        let Some(s) = &self.shared else { return };
        let put = |keys: &mut dyn Iterator<Item = u8>| {
            let n = keys.zip(&s.keys).map(|(k, to)| to.store(k, Ordering::Relaxed)).count();
            s.keys_n.store(n as u8, Ordering::Relaxed);
        };
        match self.phrase.kind {
            SeqKind::Latch => put(&mut self.pinned[..self.pinned_n].iter().map(|p| p.0)),
            SeqKind::Pairs => {
                let (keys, n) = self.layers_now();
                put(&mut keys[..n].iter().copied());
            }
            SeqKind::Bounce => put(&mut self.ball_notes()),
            _ => put(&mut self.keys[..self.keys_n].iter().copied()),
        }
        if latch {
            s.playing.store(self.playing, Ordering::Relaxed);
        }
    }
}
