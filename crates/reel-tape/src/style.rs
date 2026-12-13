/// Playback colouring applied on the read path, so changing it never alters what is on tape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub name: &'static str,
    pub bandwidth_hz: f32,
    pub hiss: f32,
    pub wow_depth: f64,
    pub wow_hz: f64,
    pub flutter_depth: f64,
    pub flutter_hz: f64,
    pub drive: f32,
}

impl Style {
    pub const CLEAN: Style = Style {
        name: "clean",
        bandwidth_hz: 0.0,
        hiss: 0.0,
        wow_depth: 0.0,
        wow_hz: 0.0,
        flutter_depth: 0.0,
        flutter_hz: 0.0,
        drive: 0.0,
    };
    pub const FINE: Style = Style {
        name: "fine",
        bandwidth_hz: 18_000.0,
        hiss: 0.0001,
        wow_depth: 0.0004,
        wow_hz: 0.5,
        flutter_depth: 0.0001,
        flutter_hz: 9.0,
        drive: 0.3,
    };
    pub const WORN: Style = Style {
        name: "worn",
        bandwidth_hz: 9_000.0,
        hiss: 0.001,
        wow_depth: 0.003,
        wow_hz: 0.7,
        flutter_depth: 0.0008,
        flutter_hz: 11.0,
        drive: 0.8,
    };
    pub const LOFI: Style = Style {
        name: "lofi",
        bandwidth_hz: 4_500.0,
        hiss: 0.004,
        wow_depth: 0.006,
        wow_hz: 1.1,
        flutter_depth: 0.002,
        flutter_hz: 13.0,
        drive: 1.5,
    };
    pub const ALL: [Style; 4] = [Style::CLEAN, Style::FINE, Style::WORN, Style::LOFI];
}
