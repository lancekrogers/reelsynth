//! What a recording leaves for the writer, on a ring whose marks are never lost.

use crate::live::Rec;
use crate::recorder::Sink;
use reel_dsp::Frame;

/// Ring slots kept free of frames so the start, end and loop marks of a pass always fit.
const CONTROL_ROOM: usize = 16;

/// Start, end and loop marks the ring had no room for, sent before anything else.
pub struct Held {
    q: [Rec; 8],
    len: usize,
    pub lost: u64,
}

impl Held {
    pub fn new() -> Held {
        Held { q: [Rec::End; 8], len: 0, lost: 0 }
    }

    pub fn retry(&mut self, tx: &mut rtrb::Producer<Rec>) {
        let mut sent = 0;
        while sent < self.len && tx.push(self.q[sent]).is_ok() {
            sent += 1;
        }
        self.q.copy_within(sent..self.len, 0);
        self.len -= sent;
    }

    pub fn send(&mut self, tx: &mut rtrb::Producer<Rec>, r: Rec) {
        self.retry(tx);
        if self.len == 0 && tx.push(r).is_ok() {
            return;
        }
        if self.len < self.q.len() {
            self.q[self.len] = r;
            self.len += 1;
        } else {
            self.lost += 1;
        }
    }
}

pub struct RingSink<'a> {
    pub tx: &'a mut rtrb::Producer<Rec>,
    pub held: &'a mut Held,
}

impl Sink for RingSink<'_> {
    fn put(&mut self, p: i64, f: Frame) {
        if self.held.len > 0 || self.tx.slots() <= CONTROL_ROOM || self.tx.push(Rec::Frame(p, f)).is_err() {
            self.held.lost += 1;
        }
    }

    fn mark(&mut self) {
        self.held.send(self.tx, Rec::Boundary);
    }
}
