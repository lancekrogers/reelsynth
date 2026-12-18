//! The hit shaper's picture: a made-up hit as recorded, and what the shaper makes of it. Its start
//! is blue, its tail gray, its level ochre, and where the one gives way to the other orange.

use super::paint::{DIM, hue};
use super::pictures::{dashed, line};
use crate::panel::Hue;
use egui::{Painter, Pos2, Rect, pos2};
use reel_dsp::Params;
use reel_dsp::sampler::{shape_hit, shaper_ms};

/// Seconds shown, the first moments drawn widest, and frames a second of the made-up hit.
const SPAN: f32 = 0.3;
const RATE: f32 = 8_000.0;
/// The level that reaches the top: twelve decibels over the hit as recorded.
const MOST: f32 = 4.0;
const COLUMNS: usize = 240;

fn made_up() -> Vec<[f32; 2]> {
    (0..=(SPAN * RATE) as usize).map(|i| [(-(i as f32) / RATE / 0.12).exp(); 2]).collect()
}

pub(super) fn draw(p: &Painter, r: Rect, params: &Params) {
    let r = r.shrink(8.0);
    let plain = made_up();
    let mut shaped = plain.clone();
    shape_hit(*params, RATE, &mut shaped);
    let y = |level: f32| r.bottom() - (level / MOST).clamp(0.0, 1.0).sqrt() * r.height();
    let drawn = |hit: &[[f32; 2]]| -> Vec<Pos2> {
        let last = hit.len() - 1;
        (0..=COLUMNS)
            .map(|i| i as f32 / COLUMNS as f32)
            .map(|x| pos2(r.left() + x * r.width(), y(hit[((x * x * last as f32) as usize).min(last)][0])))
            .collect()
    };
    dashed(p, &drawn(&plain), 1.5, DIM);
    let level = y(10f32.powf((params[1] - 0.5) * 24.0 / 20.0));
    dashed(p, &[pos2(r.left(), level), pos2(r.right(), level)], 2.0, hue(Hue::Green));
    let split = r.left() + (shaper_ms(params[3]) / 1000.0 / SPAN).sqrt() * r.width();
    let points = drawn(&shaped);
    let at = points.partition_point(|q| q.x < split).clamp(1, points.len() - 2);
    line(p, vec![pos2(split, r.top()), pos2(split, r.bottom())], 2.0, hue(Hue::Orange));
    let start: Vec<Pos2> = std::iter::once(r.left_bottom()).chain(points[..=at].iter().copied()).collect();
    line(p, start, 3.0, hue(Hue::Blue));
    line(p, points[at..].to_vec(), 3.0, hue(Hue::Violet));
}
