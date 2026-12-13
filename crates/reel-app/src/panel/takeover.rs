/// How an absolute knob (a MIDI controller) meets a value it does not match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takeover {
    /// The value jumps to the knob at once.
    Jump,
    /// Nothing changes until the knob passes the value; then it follows.
    Pickup,
    /// The value moves toward the knob's end in proportion, meeting it at the end.
    Scaled,
}

impl Takeover {
    pub const ALL: [Takeover; 3] = [Takeover::Jump, Takeover::Pickup, Takeover::Scaled];

    pub fn name(self) -> &'static str {
        match self {
            Takeover::Jump => "jump",
            Takeover::Pickup => "pickup",
            Takeover::Scaled => "scaled",
        }
    }

    pub fn from_name(s: &str) -> Option<Takeover> {
        Takeover::ALL.into_iter().find(|t| t.name() == s)
    }
}

/// One knob's state against the value it drives.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Knob {
    last: Option<f32>,
    engaged: bool,
}

const CATCH: f32 = 0.02;

impl Knob {
    /// The knob moved to `to` (0 to 1) while the value is at `now`; returns the new value, or
    /// None when the value should stay.
    pub fn moved(&mut self, mode: Takeover, now: f32, to: f32) -> Option<f32> {
        let last = self.last.replace(to);
        match mode {
            Takeover::Jump => Some(to),
            Takeover::Pickup => {
                let crossed = last.is_some_and(|l| (l - now) * (to - now) <= 0.0);
                if self.engaged || (to - now).abs() <= CATCH || crossed {
                    self.engaged = true;
                    Some(to)
                } else {
                    None
                }
            }
            Takeover::Scaled => {
                let l = last?;
                let d = to - l;
                let v = if d > 0.0 && l < 1.0 {
                    now + d * (1.0 - now) / (1.0 - l)
                } else if d < 0.0 && l > 0.0 {
                    now + d * now / l
                } else {
                    now
                };
                Some(v.clamp(0.0, 1.0))
            }
        }
    }
}
