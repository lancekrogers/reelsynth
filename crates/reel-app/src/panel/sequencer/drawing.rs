//! The page of the drawn line: the cursor, the path drawn so far in the order it was drawn, and
//! the heights of it that sound.

use reel_core::seq::{COLUMNS, LINE_LOW, ROOT, ROWS};

/// The most points a drawing keeps.
pub const POINTS: usize = 4_096;

/// A place on the page, and whether the line runs to it from the point before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: u8,
    pub y: u8,
    pub joined: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawing {
    pub points: Vec<Point>,
    /// The cursor: a column, and semitones above the foot of the page.
    pub x: u8,
    pub y: u8,
    /// What the last wipe took away, for bringing it back.
    wiped: Vec<Point>,
}

impl Default for Drawing {
    fn default() -> Drawing {
        Drawing { points: Vec::new(), x: 0, y: ROOT - LINE_LOW, wiped: Vec::new() }
    }
}

fn nudged(v: u8, by: i32, n: usize) -> u8 {
    (v as i32 + by).clamp(0, n as i32 - 1) as u8
}

impl Drawing {
    /// Moves the cursor without drawing.
    pub fn go(&mut self, dx: i32, dy: i32) {
        self.x = nudged(self.x, dx, COLUMNS);
        self.y = nudged(self.y, dy, ROWS);
    }

    /// The cursor to the height of `note`; false when the page does not reach it.
    pub fn to_note(&mut self, note: u8) -> bool {
        let y = note as i32 - LINE_LOW as i32;
        self.y = y.clamp(0, ROWS as i32 - 1) as u8;
        (0..ROWS as i32).contains(&y)
    }

    /// Draws from the cursor, a point a step; false when the page holds no more.
    pub fn draw(&mut self, dx: i32, dy: i32) -> bool {
        for _ in 0..dx.unsigned_abs().max(dy.unsigned_abs()) {
            let from = Point { x: self.x, y: self.y, joined: false };
            let (x, y) = (nudged(self.x, dx.signum(), COLUMNS), nudged(self.y, dy.signum(), ROWS));
            if (x, y) == (from.x, from.y) {
                break;
            }
            if self.points.len() + 2 > POINTS {
                return false;
            }
            if self.points.last().is_none_or(|p| (p.x, p.y) != (from.x, from.y)) {
                self.points.push(from);
            }
            self.points.push(Point { x, y, joined: true });
            (self.x, self.y) = (x, y);
        }
        true
    }

    /// Goes back along the line by `steps`, taking it away; false when nothing was left.
    pub fn trace_back(&mut self, steps: u32) -> bool {
        let any = !self.points.is_empty();
        for _ in 0..steps {
            let Some(p) = self.points.pop() else { break };
            (self.x, self.y) = (p.x, p.y);
            if let Some(last) = self.points.last().copied().filter(|_| p.joined) {
                (self.x, self.y) = (last.x, last.y);
                if !last.joined {
                    self.points.pop();
                }
            }
        }
        any
    }

    /// Wipes the page, or brings back what the last wipe took when it is empty. True when
    /// there is a drawing now.
    pub fn wipe(&mut self) -> bool {
        std::mem::swap(&mut self.points, &mut self.wiped);
        if self.points.is_empty() {
            return false;
        }
        self.wiped.clear();
        true
    }

    pub fn can_bring_back(&self) -> bool {
        self.points.is_empty() && !self.wiped.is_empty()
    }

    /// The heights that sound in each column. Where the line goes straight up or down it jumps:
    /// only the height it leaves from sounds.
    pub fn columns(&self) -> [u32; COLUMNS] {
        let mut out = [0; COLUMNS];
        for (i, p) in self.points.iter().enumerate() {
            let jumps = self.points.get(i + 1).is_some_and(|n| n.joined && n.x == p.x);
            if !jumps {
                out[p.x as usize] |= 1 << p.y;
            }
        }
        out
    }

    /// Each stroke as its first point and its moves: `r`, `l`, `u` or `d` and how far.
    pub fn to_text(&self) -> String {
        let mut out = format!("{}.{}", self.x, self.y);
        let mut run: Option<(char, usize)> = None;
        let end = |out: &mut String, run: &mut Option<(char, usize)>| {
            if let Some((c, n)) = run.take() {
                out.push_str(&format!("{c}{n}"));
            }
        };
        for (i, p) in self.points.iter().enumerate() {
            if !p.joined {
                end(&mut out, &mut run);
                out.push_str(&format!(" {}.{}", p.x, p.y));
                continue;
            }
            let from = self.points[i - 1];
            let c = match (p.x as i32 - from.x as i32, p.y as i32 - from.y as i32) {
                (1, _) => 'r',
                (-1, _) => 'l',
                (_, 1) => 'u',
                _ => 'd',
            };
            match &mut run {
                Some((was, n)) if *was == c => *n += 1,
                _ => {
                    end(&mut out, &mut run);
                    run = Some((c, 1));
                }
            }
        }
        end(&mut out, &mut run);
        out
    }

    pub fn from_text(text: &str) -> Option<Drawing> {
        let mut d = Drawing::default();
        let mut parts = text.split(' ');
        let cursor = place(parts.next()?)?;
        for stroke in parts {
            let start = stroke.find(|c: char| c.is_ascii_lowercase()).unwrap_or(stroke.len());
            (d.x, d.y) = place(&stroke[..start])?;
            let mut moves = &stroke[start..];
            while let Some(c) = moves.chars().next() {
                let digits = moves[1..].find(|c: char| !c.is_ascii_digit()).map_or(moves.len(), |i| i + 1);
                let n = moves[1..digits].parse::<i32>().ok().filter(|n| *n <= COLUMNS as i32)?;
                let (dx, dy) = match c {
                    'r' => (n, 0),
                    'l' => (-n, 0),
                    'u' => (0, n),
                    'd' => (0, -n),
                    _ => return None,
                };
                d.draw(dx, dy);
                moves = &moves[digits..];
            }
        }
        (d.x, d.y) = cursor;
        Some(d)
    }
}

fn place(t: &str) -> Option<(u8, u8)> {
    let (x, y) = t.split_once('.')?;
    let (x, y) = (x.parse().ok()?, y.parse().ok()?);
    ((x as usize) < COLUMNS && (y as usize) < ROWS).then_some((x, y))
}
