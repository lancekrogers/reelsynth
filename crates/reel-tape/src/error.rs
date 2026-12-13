use std::fmt;
use std::io;
use std::path::PathBuf;

#[derive(Debug)]
pub enum TapeError {
    Io { what: String, source: io::Error },
    Corrupt { path: PathBuf, line: usize, reason: String },
    NoSuchTape(String),
    AllSlotsUsed(usize),
    BadName(String),
    NotOnDisk,
}

impl TapeError {
    pub fn io(what: impl Into<String>, source: io::Error) -> Self {
        TapeError::Io { what: what.into(), source }
    }
}

impl fmt::Display for TapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TapeError::Io { what, source } => write!(f, "{what}: {source}"),
            TapeError::Corrupt { path, line, reason } => write!(f, "{} line {line}: {reason}", path.display()),
            TapeError::NoSuchTape(id) => write!(f, "no tape called {id}"),
            TapeError::AllSlotsUsed(n) => write!(f, "all {n} tapes are in use; erase one first"),
            TapeError::BadName(why) => write!(f, "tape name {why}"),
            TapeError::NotOnDisk => write!(f, "this tape has no folder to save to"),
        }
    }
}

impl std::error::Error for TapeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            TapeError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
