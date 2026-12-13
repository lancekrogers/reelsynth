#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Env {
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

impl Env {
    pub const MIN_ATTACK: f32 = 0.002;
    pub const MIN_RELEASE: f32 = 0.005;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Idle,
    Attack,
    Decay,
    Release,
}

#[derive(Clone, Debug)]
pub struct Adsr {
    pub stage: Stage,
    pub level: f32,
    value: f64,
    attack_step: f64,
    decay_coef: f64,
    release_coef: f64,
    sustain: f64,
}

/// Coefficient that reaches -60 dB in `seconds`. Kept in f64: at high internal rates an f32
/// coefficient this close to 1 would change the decay time.
fn coef(seconds: f32, sr: f32) -> f64 {
    (-6.9078 / (seconds as f64 * sr as f64)).exp()
}

impl Adsr {
    pub fn new(env: Env, sr: f32) -> Self {
        Adsr {
            stage: Stage::Idle,
            level: 0.0,
            value: 0.0,
            attack_step: 1.0 / (env.attack.max(Env::MIN_ATTACK) as f64 * sr as f64),
            decay_coef: coef(env.decay.max(0.001), sr),
            release_coef: coef(env.release.max(Env::MIN_RELEASE), sr),
            sustain: env.sustain.clamp(0.0, 1.0) as f64,
        }
    }

    /// Takes new times and sustain level, keeping the stage and level reached.
    pub fn retune(&mut self, env: Env, sr: f32) {
        let fresh = Adsr::new(env, sr);
        self.attack_step = fresh.attack_step;
        self.decay_coef = fresh.decay_coef;
        self.release_coef = fresh.release_coef;
        self.sustain = fresh.sustain;
    }

    pub fn gate_on(&mut self) {
        self.stage = Stage::Attack;
    }

    pub fn gate_off(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
    }

    pub fn step(&mut self) -> f32 {
        match self.stage {
            Stage::Idle => self.value = 0.0,
            Stage::Attack => {
                self.value += self.attack_step;
                if self.value >= 1.0 {
                    self.value = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.value = self.sustain + (self.value - self.sustain) * self.decay_coef;
            }
            Stage::Release => {
                self.value *= self.release_coef;
                if self.value < 1e-5 {
                    self.value = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.level = self.value as f32;
        self.level
    }
}
