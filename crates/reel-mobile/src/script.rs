//! Presses given to a simulator with `--do`, as it takes no touches from a script. Words split
//! by commas: a
//! control's name presses it, `wait:2` waits, `key:4` holds a key, `up` lets go, `row:Export`
//! taps the list's row that says so, `turn:0:3` turns an encoder, `say` logs the panel's lines.

use reel_app::panel::{Action, Control, Model, RowAction, Source, View};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub struct Script {
    left: VecDeque<String>,
    until: Instant,
}

impl Script {
    pub fn new(words: &str) -> Script {
        let left = words.split(',').map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect();
        Script { left, until: Instant::now() + Duration::from_secs(1) }
    }

    /// The next step, once its time has come.
    pub fn step(&mut self, m: &mut Model) {
        if Instant::now() < self.until {
            return;
        }
        let Some(word) = self.left.pop_front() else { return };
        self.until = Instant::now() + Duration::from_millis(120);
        let (what, arg) = word.split_once(':').unwrap_or((&word, ""));
        match what {
            "wait" => self.until = Instant::now() + Duration::from_secs_f64(arg.parse().unwrap_or(1.0)),
            "key" => m.act(Action::KeyDown { key: arg.parse().unwrap_or(0), source: Source::Mouse, position: None }),
            "up" => m.act(Action::KeyUp { source: Source::Mouse }),
            "turn" => {
                let (e, n) = arg.split_once(':').unwrap_or((arg, "1"));
                m.act(Action::Turn { encoder: e.parse().unwrap_or(0), steps: n.parse().unwrap_or(1) });
            }
            "row" => {
                let rows = View::of(m).list.map(|l| l.rows).unwrap_or_default();
                match rows.iter().position(|r| !r.heading && r.label.contains(arg)) {
                    Some(i) => m.act(Action::Row(RowAction::Tap(i))),
                    None => log::warn!("script: no row {arg:?}"),
                }
            }
            "say" => {
                let v = View::of(m);
                log::info!(
                    "script: {} | {} | {} | busy {}",
                    v.readout,
                    v.coach,
                    v.status,
                    reel_app::panel::tablet::busy(m)
                );
                for r in v.list.iter().flat_map(|l| &l.rows) {
                    log::info!("script:   {} . {}", r.label, r.detail);
                }
            }
            name => match Control::all().into_iter().find(|c| c.label() == name) {
                Some(c) => {
                    m.act(Action::Press(c));
                    m.act(Action::Release(c));
                }
                None => log::warn!("script: no control {name:?}"),
            },
        }
    }
}
