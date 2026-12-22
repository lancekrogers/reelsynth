//! Where the app keeps its per-user files: the settings file in the platform's config folder
//! and sounds and tapes in its data folder. `REELSYNTH_CONFIG_DIR` and `REELSYNTH_DATA_DIR`
//! override both, as do the XDG variables on Linux. Exports go to the Music folder unless
//! `REELSYNTH_EXPORT_DIR` says otherwise; nothing is written there until the user chooses.

use std::path::{Path, PathBuf};

pub const APP: &str = "reelsynth";
pub const CONFIG_ENV: &str = "REELSYNTH_CONFIG_DIR";
pub const DATA_ENV: &str = "REELSYNTH_DATA_DIR";
pub const EXPORT_ENV: &str = "REELSYNTH_EXPORT_DIR";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Mac,
    Windows,
    Ios,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(target_os = "ios") {
            Platform::Ios
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    pub config: PathBuf,
    pub data: PathBuf,
    /// Where the export dialog starts.
    pub exports: PathBuf,
}

impl Dirs {
    pub fn settings_file(&self) -> PathBuf {
        self.config.join("settings")
    }

    pub fn sounds(&self) -> PathBuf {
        self.data.join("sounds")
    }

    /// The sounds in the sixteen slots as they were left.
    pub fn slots(&self) -> PathBuf {
        self.data.join("slots")
    }

    /// The two kept mixdowns.
    pub fn mixdowns(&self) -> PathBuf {
        self.data.join("mixdowns")
    }

    /// A tablet's folders: a person sees only `data`, so exports go into it.
    pub fn on_tablet(config: PathBuf, data: PathBuf) -> Dirs {
        let exports = data.join("exports");
        Dirs { config, data, exports }
    }

    /// Every folder under `root`, for tests and scratch runs.
    pub fn under(root: &Path) -> Dirs {
        Dirs { config: root.join("config"), data: root.join("data"), exports: root.join("exports") }
    }
}

fn set(env: &dyn Fn(&str) -> Option<String>, key: &str) -> Option<PathBuf> {
    env(key).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The folders for `platform` from the environment `env`; None when no home folder is known.
pub fn resolve(platform: Platform, env: &dyn Fn(&str) -> Option<String>) -> Option<Dirs> {
    let home = set(env, "HOME").or_else(|| set(env, "USERPROFILE"));
    if platform == Platform::Ios {
        let home = home?;
        return Some(Dirs::on_tablet(home.join("Library/Application Support").join(APP), home.join("Documents")));
    }
    let (config, data) = match platform {
        Platform::Linux => (
            set(env, "XDG_CONFIG_HOME").or_else(|| home.as_ref().map(|h| h.join(".config"))),
            set(env, "XDG_DATA_HOME").or_else(|| home.as_ref().map(|h| h.join(".local/share"))),
        ),
        Platform::Mac => {
            let base = home.as_ref().map(|h| h.join("Library/Application Support"));
            (base.clone(), base)
        }
        Platform::Windows => {
            let base = set(env, "APPDATA");
            (base.clone(), base)
        }
        Platform::Ios => (home.clone(), home.clone()),
    };
    let config = set(env, CONFIG_ENV).or_else(|| config.map(|c| c.join(APP)))?;
    let data = set(env, DATA_ENV).or_else(|| data.map(|d| d.join(APP)))?;
    let music = match platform {
        Platform::Linux => set(env, "XDG_MUSIC_DIR").or_else(|| home.as_ref().map(|h| h.join("Music"))),
        Platform::Mac | Platform::Windows | Platform::Ios => home.as_ref().map(|h| h.join("Music")),
    };
    let exports = set(env, EXPORT_ENV).or_else(|| music.map(|m| m.join(APP))).unwrap_or_else(|| data.join("exports"));
    Some(Dirs { config, data, exports })
}

/// The folders from this process's environment.
pub fn from_env() -> Option<Dirs> {
    let env = |k: &str| std::env::var(k).ok();
    resolve(Platform::current(), &env)
}

/// True when both folders are overridden and neither is under the home folder: what a test or
/// a scratch run must see before it writes anything.
pub fn is_scratch(dirs: &Dirs, env: &dyn Fn(&str) -> Option<String>) -> bool {
    let home = set(env, "HOME").or_else(|| set(env, "USERPROFILE"));
    let overridden = set(env, CONFIG_ENV).is_some() && set(env, DATA_ENV).is_some();
    let under_home = home.is_some_and(|h| dirs.config.starts_with(&h) || dirs.data.starts_with(&h));
    overridden && !under_home
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |k| map.get(k).cloned()
    }

    #[test]
    fn each_platform_has_its_own_folders_and_the_overrides_win() {
        let linux = resolve(Platform::Linux, &env(&[("HOME", "/h")])).unwrap();
        assert_eq!(linux.settings_file(), PathBuf::from("/h/.config/reelsynth/settings"));
        assert_eq!(linux.sounds(), PathBuf::from("/h/.local/share/reelsynth/sounds"));
        let mac = resolve(Platform::Mac, &env(&[("HOME", "/u")])).unwrap();
        assert_eq!(mac.config, PathBuf::from("/u/Library/Application Support/reelsynth"));
        let ipad = resolve(Platform::Ios, &env(&[("HOME", "/i")])).unwrap();
        assert_eq!(ipad.config, PathBuf::from("/i/Library/Application Support/reelsynth"));
        assert_eq!(ipad.exports, PathBuf::from("/i/Documents/exports"), "where the Files app shows it");
        assert!(resolve(Platform::Linux, &env(&[])).is_none());
        assert_eq!(linux.exports, PathBuf::from("/h/Music/reelsynth"), "exports start in the Music folder");
        let e = env(&[("HOME", "/h"), (EXPORT_ENV, "/x")]);
        assert_eq!(resolve(Platform::Mac, &e).unwrap().exports, PathBuf::from("/x"));
        let e = env(&[("HOME", "/h"), (CONFIG_ENV, "/s/c"), (DATA_ENV, "/s/d")]);
        for p in [Platform::Linux, Platform::Mac, Platform::Windows] {
            let d = resolve(p, &e).unwrap();
            assert_eq!((d.config, d.data), (PathBuf::from("/s/c"), PathBuf::from("/s/d")));
        }
    }

    #[test]
    fn only_overridden_folders_outside_home_count_as_scratch() {
        let check = |pairs: &[(&str, &str)]| {
            let e = env(pairs);
            is_scratch(&resolve(Platform::Linux, &e).unwrap(), &e)
        };
        assert!(!check(&[("HOME", "/h")]));
        assert!(!check(&[("HOME", "/h"), (CONFIG_ENV, "/t/c")]));
        assert!(!check(&[("HOME", "/h"), (CONFIG_ENV, "/h/c"), (DATA_ENV, "/h/d")]));
        assert!(check(&[("HOME", "/h"), (CONFIG_ENV, "/t/c"), (DATA_ENV, "/t/d")]));
    }
}
