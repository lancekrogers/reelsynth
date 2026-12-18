use crate::preset::{PresetError, Presets};
use crate::sound::{Sound, clean_name, swapped_env};
use crate::stamp::Stamp;
use reel_dsp::measure::demo_settings;
use reel_dsp::{Env, Kind};
use std::path::{Path, PathBuf};

pub const SLOTS: usize = 8;

/// A sound slot: what plays now, what was last saved or loaded, and its file.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub sound: Sound,
    pub saved: Sound,
    pub file: Option<PathBuf>,
    /// The envelope from before the sound was given a drum engine.
    kept_env: Option<Env>,
}

impl Slot {
    fn new(sound: Sound) -> Self {
        Slot { saved: sound.clone(), sound, file: None, kept_env: None }
    }

    /// True when the sound differs from its last save.
    pub fn changed(&self) -> bool {
        self.sound != self.saved
    }
}

/// The eight sound slots of synth or drum mode, one of them selected.
#[derive(Clone, Debug, PartialEq)]
pub struct Bank {
    slots: Vec<Slot>,
    selected: usize,
}

impl Bank {
    fn new(sounds: Vec<Sound>) -> Self {
        assert_eq!(sounds.len(), SLOTS);
        Bank { slots: sounds.into_iter().map(Slot::new).collect(), selected: 0 }
    }

    /// The starting synth sounds: eight of the approved demo settings.
    pub fn synth() -> Self {
        let pick = [
            (Kind::Fm, 0),
            (Kind::Fm, 1),
            (Kind::Fm, 2),
            (Kind::String, 0),
            (Kind::String, 1),
            (Kind::String, 3),
            (Kind::Phase, 1),
            (Kind::Phase, 3),
        ];
        Bank::new(pick.iter().map(|&(k, i)| starting(k, i, None)).collect())
    }

    /// The starting drum sounds: the other four demo settings and four short ones, until drum
    /// kits exist.
    pub fn drum() -> Self {
        let short = Some(0.15);
        let pick = [
            (Kind::Fm, 3, None),
            (Kind::String, 2, None),
            (Kind::Phase, 0, None),
            (Kind::Phase, 2, None),
            (Kind::Fm, 1, short),
            (Kind::String, 0, short),
            (Kind::Fm, 3, short),
            (Kind::Phase, 2, short),
        ];
        Bank::new(pick.iter().map(|&(k, i, d)| starting(k, i, d)).collect())
    }

    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    pub fn slot(&self, i: usize) -> &Slot {
        &self.slots[i.min(SLOTS - 1)]
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Selects slot `i`; its sound is what the keys play from now on.
    pub fn select(&mut self, i: usize) -> &Sound {
        self.selected = i.min(SLOTS - 1);
        &self.slots[self.selected].sound
    }

    pub fn sound(&self) -> &Sound {
        &self.slots[self.selected].sound
    }

    fn get(&mut self, i: usize) -> Result<&mut Slot, PresetError> {
        self.slots.get_mut(i).ok_or(PresetError::NoSuchSlot(i))
    }

    /// Changes the selected sound in place, such as an encoder turn.
    pub fn edit(&mut self, f: impl FnOnce(&mut Sound)) {
        let i = self.selected;
        f(&mut self.slots[i].sound);
    }

    /// Puts a whole sound into slot `i`; it becomes the slot's saved state too.
    pub fn load(&mut self, i: usize, sound: Sound, file: Option<PathBuf>) -> Result<(), PresetError> {
        let slot = self.get(i)?;
        slot.saved = sound.clone();
        slot.sound = sound;
        slot.file = file;
        slot.kept_env = None;
        Ok(())
    }

    /// Changes only the engine of slot `i`, keeping envelope, effect, modulator and play mode;
    /// drums with a sound per key get an envelope that lets them ring until another engine
    /// takes over.
    pub fn swap_engine(&mut self, i: usize, engine: Kind) -> Result<(), PresetError> {
        let slot = self.get(i)?;
        let (env, kept) = swapped_env(slot.sound.engine, engine, slot.sound.env, slot.kept_env);
        slot.sound = Sound { env, ..slot.sound.with_engine(engine) };
        slot.kept_env = kept;
        Ok(())
    }

    /// Gives slot `i` random engine, effect and modulator values.
    pub fn randomise(&mut self, i: usize, seed: u64) -> Result<(), PresetError> {
        let slot = self.get(i)?;
        slot.sound = slot.sound.randomised(seed);
        Ok(())
    }

    /// Puts slot `i` back to its last save.
    pub fn revert(&mut self, i: usize) -> Result<(), PresetError> {
        let slot = self.get(i)?;
        slot.sound = slot.saved.clone();
        slot.kept_env = None;
        Ok(())
    }

    /// Renames the sound in slot `i`; saving keeps the name.
    pub fn rename(&mut self, i: usize, name: &str) -> Result<(), PresetError> {
        let name = clean_name(name).ok_or(PresetError::BadName)?;
        self.get(i)?.sound.name = name;
        Ok(())
    }

    /// The saved file `from`, or the folder of that path, is now `to`: slots that came from it
    /// follow, under the sound's new name if it has one.
    pub fn moved(&mut self, from: &Path, to: &Path, name: Option<&str>) {
        for s in &mut self.slots {
            let Some(rest) = s.file.as_ref().and_then(|f| f.strip_prefix(from).ok()) else { continue };
            s.file = Some(if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) });
            if let Some(n) = name {
                if s.sound.name == s.saved.name {
                    s.sound.name = n.into();
                }
                s.saved.name = n.into();
            }
        }
    }

    /// The saved file `file` was deleted: slots that came from it keep the sound, and the next
    /// save makes a new file. Returns those slots.
    pub fn forget(&mut self, file: &Path) -> Vec<usize> {
        let from = |s: &Slot| s.file.as_deref() == Some(file);
        let out = (0..SLOTS).filter(|i| from(&self.slots[*i])).collect();
        self.slots.iter_mut().filter(|s| from(s)).for_each(|s| s.file = None);
        out
    }

    /// Saves slot `i` to `presets`. With a name, the sound is renamed first; without one, it is
    /// named from `now` and always goes to a new file. Saving again under the name of the slot's
    /// own file replaces that file; any other save makes a new file. Returns the file.
    pub fn save(
        &mut self,
        i: usize,
        presets: &Presets,
        name: Option<&str>,
        now: Stamp,
    ) -> Result<PathBuf, PresetError> {
        let slot = self.get(i)?;
        let mut sound = slot.sound.clamped();
        sound.name = match name {
            Some(n) => clean_name(n).ok_or(PresetError::BadName)?,
            None => now.name(),
        };
        let same_file = slot
            .file
            .as_ref()
            .filter(|p| name.is_some() && p.parent() == Some(presets.dir()) && slot.saved.name == sound.name);
        let path = match same_file {
            Some(p) => {
                presets.write(p, &sound)?;
                p.clone()
            }
            None => presets.save_new(&sound)?,
        };
        slot.saved = sound.clone();
        slot.sound = sound;
        slot.file = Some(path.clone());
        Ok(path)
    }
}

fn starting(kind: Kind, index: usize, decay: Option<f32>) -> Sound {
    let s = &demo_settings(kind)[index];
    let mut env = s.env;
    let mut name = s.label.replace('_', " ");
    if let Some(d) = decay {
        env.decay = d;
        env.sustain = 0.0;
        env.release = env.release.min(d);
        name = format!("{name} short");
    }
    Sound { engine_shifted: s.shifted, ..Sound::new(&name, kind, s.params, env) }
}

/// The sounds of synth and drum mode.
#[derive(Clone, Debug, PartialEq)]
pub struct Sounds {
    pub synth: Bank,
    pub drum: Bank,
}

impl Default for Sounds {
    fn default() -> Self {
        Sounds { synth: Bank::synth(), drum: Bank::drum() }
    }
}
