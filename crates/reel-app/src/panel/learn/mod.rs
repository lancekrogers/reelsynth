//! LEARN, added around the hardware's controls: lessons walk a newcomer through the panel one
//! plain sentence at a time on a practice tape, outlining the controls each step needs and
//! seeing from the app's state when it is done. Help on, a press says what a control does.

pub mod explain;
pub mod lessons;
pub mod practice;

use std::path::PathBuf;

use super::lists::ListRow;
use super::model::Model;
use super::types::{Action, Control, Overlay};
pub use lessons::{LESSONS, Lesson, Step};

/// Seconds a finished step's "what just happened" shows before the next step begins.
pub const CONFIRM: f64 = 1.6;
/// Settings keys: the lessons done, and whether the first launch offered them.
pub const PROGRESS: &str = "learn.done";
pub const OFFERED: &str = "learn.offered";

/// What the LEARN buttons and keys ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    /// The first launch's offer: the first lesson, the list, or not now.
    Start,
    List,
    NotNow,
    Open(usize),
    Back,
    Skip,
    Quit,
}

#[derive(Default)]
pub struct Learn {
    pub run: Option<Run>,
    stash: Option<Box<practice::Stash>>,
    /// The first launch offers the lessons on the display.
    pub offer: bool,
    /// Keys played, for the steps that ask for notes.
    pub notes: u32,
    /// What help said about the last control pressed.
    pub card: Option<(String, String)>,
    /// A control whose press help took; its release is taken too.
    swallowed: Option<Control>,
    /// The folder practice folders are made in; none uses the system's temp folder.
    pub practice: Option<PathBuf>,
}

pub struct Run {
    pub lesson: usize,
    pub at: usize,
    /// Done; the next step begins at this time.
    pub done_at: Option<f64>,
    pub finished: bool,
    mark: Mark,
    /// What the last press was when it was not the step's, and when.
    pub note: Option<(String, String, f64)>,
}

impl Run {
    pub fn lesson(&self) -> &'static Lesson {
        &LESSONS[self.lesson]
    }

    pub fn step(&self) -> &'static Step {
        &self.lesson().steps[self.at.min(self.lesson().steps.len() - 1)]
    }
}

/// The app when a step began, and the controls used since.
pub struct Mark {
    pub sound: reel_core::Sound,
    pub takes: [usize; 4],
    pub all: usize,
    pub speed: f64,
    pub loop_out: Option<i64>,
    pub mix: reel_core::mixer::Mix,
    pub notes: u32,
    pub exports: usize,
    used: Vec<Control>,
}

impl Mark {
    fn take(m: &Model) -> Mark {
        let takes = std::array::from_fn(|t| m.tape.tape.tracks[t].takes.len());
        Mark {
            sound: m.sound().clone(),
            takes,
            all: takes.iter().sum(),
            speed: m.tape.speed,
            loop_out: m.tape.live.loop_out,
            mix: m.mixer.mix,
            notes: m.learn.notes,
            exports: m.last_export.len(),
            used: Vec::new(),
        }
    }

    pub fn used(&self, c: Control) -> bool {
        self.used.contains(&c)
    }
}

/// Lessons done, by id, from the settings.
pub fn done(m: &Model) -> Vec<String> {
    m.settings
        .get(PROGRESS)
        .map_or_else(Vec::new, |v| v.split(',').filter(|s| !s.is_empty()).map(String::from).collect())
}

/// On the first launch with a data folder, the display offers the lessons.
pub fn first_launch(m: &mut Model) {
    m.learn.offer = m.dirs.is_some() && m.settings.get(OFFERED).is_none();
}

fn offered(m: &mut Model) {
    if m.learn.offer {
        m.learn.offer = false;
        m.settings.set(OFFERED, Some("yes"));
        m.changed();
    }
}

/// Lesson `i` from its first step, on a fresh practice tape.
pub fn start(m: &mut Model, i: usize) {
    let Some(lesson) = LESSONS.get(i) else { return };
    offered(m);
    if m.learn.run.is_some() {
        quit(m, false);
    }
    match practice::open(m, lesson.start) {
        Ok(stash) => m.learn.stash = Some(stash),
        Err(e) => {
            m.status = format!("The lesson cannot start: {e}");
            return;
        }
    }
    let mark = Mark::take(m);
    m.learn.run = Some(Run { lesson: i, at: 0, done_at: None, finished: false, mark, note: None });
    m.status = "On a practice tape: your own work waits".into();
}

/// Ends the lesson and puts the user's work back; `finished` saves it as done.
pub fn quit(m: &mut Model, finished: bool) {
    let Some(run) = m.learn.run.take() else { return };
    if let Some(stash) = m.learn.stash.take() {
        practice::close(m, stash);
    }
    let lesson = run.lesson();
    if finished {
        let mut d = done(m);
        if !d.iter().any(|x| x == lesson.id) {
            d.push(lesson.id.into());
        }
        m.settings.set(PROGRESS, Some(&d.join(",")));
        m.changed();
        m.status = format!("Lesson done: {}. Your own work is back", lesson.name);
    } else {
        m.status = format!("Lesson left: {}. Your own work is back", lesson.name);
    }
}

fn goto(m: &mut Model, at: usize) {
    let mark = Mark::take(m);
    if let Some(r) = m.learn.run.as_mut() {
        r.at = at;
        r.done_at = None;
        r.note = None;
        r.mark = mark;
    }
}

pub fn nav(m: &mut Model, n: Nav) {
    match n {
        Nav::Start => start(m, next_lesson(m)),
        Nav::List => {
            offered(m);
            m.overlay = Some(Overlay::Lessons { sel: 1 + next_lesson(m) });
            m.status = "LEARN: tap a lesson; your own work waits while it runs".into();
        }
        Nav::NotNow => {
            offered(m);
            m.status = "LEARN is the first row of MENU whenever you want it (or F12)".into();
        }
        Nav::Open(i) => {
            m.overlay = None;
            start(m, i);
        }
        Nav::Back => {
            let at = m.learn.run.as_ref().map_or(0, |r| r.at.saturating_sub(1));
            goto(m, at);
        }
        Nav::Skip => advance(m),
        Nav::Quit => quit(m, false),
    }
}

fn next_lesson(m: &Model) -> usize {
    let d = done(m);
    LESSONS.iter().position(|l| !d.iter().any(|x| x == l.id)).unwrap_or(0)
}

fn advance(m: &mut Model) {
    let Some(r) = m.learn.run.as_ref() else { return };
    if r.at + 1 >= r.lesson().steps.len() {
        quit(m, true);
    } else {
        let at = r.at + 1;
        goto(m, at);
    }
}

/// Controls that never count as a wrong press: they only change what the next press does.
fn neutral(c: Control) -> bool {
    matches!(c, Control::Shift | Control::Help | Control::Encoder(_))
}

/// Takes the press before the panel does: help explains it, the lesson notes a wrong one.
/// True when the press is used up here.
pub fn before(m: &mut Model, a: &Action) -> bool {
    match *a {
        Action::Learn(n) => {
            nav(m, n);
            true
        }
        Action::Release(c) if m.learn.swallowed == Some(c) => {
            m.learn.swallowed = None;
            true
        }
        Action::Press(c) if m.help && !matches!(c, Control::Help | Control::Shift | Control::Back) => {
            let (name, job) = super::folders::explain(m, c)
                .or_else(|| super::com::explain(m, c))
                .or_else(|| super::sync::explain(m, c))
                .unwrap_or_else(|| explain::explain(c, m.shift(), m.mode));
            m.status = format!("{name}: what it does is on the display");
            m.learn.card = Some((name, job));
            m.learn.swallowed = Some(c);
            m.shift_latched = false;
            true
        }
        Action::Press(c) => {
            if m.learn.offer && c != Control::Shift {
                offered(m);
            }
            let (shift, mode, now) = (m.shift(), m.mode, m.now);
            if let Some(r) = m.learn.run.as_mut() {
                r.mark.used.push(c);
                let step = r.step();
                if step.controls.contains(&c) {
                    r.note = None;
                } else if !step.controls.is_empty() && !neutral(c) && r.done_at.is_none() {
                    let (name, job) = explain::explain(c, shift, mode);
                    r.note = Some((format!("That was {name}"), format!("{job}. This step: {}", step.said()), now));
                }
            }
            false
        }
        _ => false,
    }
}

/// After the panel: counts notes, and moves the lesson on when its step is done.
pub fn after(m: &mut Model, a: &Action) {
    if !m.help {
        m.learn.card = None;
    }
    if matches!(a, Action::KeyDown { .. }) {
        m.learn.notes += 1;
    }
    let Some(r) = m.learn.run.as_ref() else { return };
    if let Some(t) = r.done_at {
        if m.now - t >= CONFIRM {
            advance(m);
        }
        return;
    }
    if (r.step().done)(m, &r.mark) {
        let then = r.step().then;
        let now = m.now;
        if let Some(r) = m.learn.run.as_mut() {
            r.done_at = Some(now);
            r.note = None;
        }
        m.status = format!("Done: {then}");
    }
}

/// Seconds a wrong press's explanation stays on the display.
pub const NOTE: f64 = 4.0;

/// What the last wrong press was, while it shows.
pub fn note(m: &Model) -> Option<(String, String)> {
    let (t, s, at) = m.learn.run.as_ref()?.note.clone()?;
    (m.now - at < NOTE).then_some((t, s))
}

/// The step's sentence for the coach line, with the lesson and step numbers.
pub fn coach(m: &Model) -> Option<String> {
    let r = m.learn.run.as_ref()?;
    let n = r.lesson().steps.len();
    let head = format!("{}/{}", r.at + 1, n);
    Some(match r.done_at {
        Some(_) => format!("{head} done: {}", r.step().then),
        None => format!("{head}: {}", r.step().said()),
    })
}

/// The controls to outline now.
pub fn outlined(m: &Model) -> Vec<Control> {
    m.learn.run.as_ref().filter(|r| r.done_at.is_none()).map_or_else(Vec::new, |r| r.step().controls.to_vec())
}

/// The buttons LEARN shows: the offer's on the display, or the lesson's beside the coach line.
pub fn buttons(m: &Model) -> Vec<(Nav, &'static str)> {
    if m.learn.run.is_some() {
        vec![(Nav::Back, "Back"), (Nav::Skip, "Skip step"), (Nav::Quit, "Quit")]
    } else if m.learn.offer {
        vec![(Nav::Start, "Start"), (Nav::List, "All lessons"), (Nav::NotNow, "Not now")]
    } else {
        Vec::new()
    }
}

/// The lesson list's rows: each lesson with its chapter, marked when done.
pub fn rows(m: &Model) -> Vec<ListRow> {
    let d = done(m);
    let mut out = vec![ListRow::heading("Lessons, in the order of the hardware guide's chapters")];
    for (i, l) in LESSONS.iter().enumerate() {
        let mark = d.iter().any(|x| x == l.id);
        let detail = format!("{}, {} steps{}", l.chapter, l.steps.len(), if mark { ", done" } else { "" });
        out.push(ListRow { label: format!("{}. {}", i + 1, l.name), detail, mark, ..ListRow::default() });
    }
    out.push(ListRow::heading("What is this? Press help, then any control: it says what the control does"));
    out
}

/// A row of the lesson list was used.
pub fn row(m: &mut Model, i: usize) {
    if (1..=LESSONS.len()).contains(&i) {
        nav(m, Nav::Open(i - 1));
    }
}
