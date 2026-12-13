//! Learns where the touchscreen sits under the window by pairing touches seen on both paths.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::fit::{Affine, Pair, Point, fit_robust, residual};

/// A window touch-down can come this long after its device twin...
const LATE: Duration = Duration::from_millis(250);
/// ...or this long before it (the reader thread was slow).
const EARLY: Duration = Duration::from_millis(60);
/// Two candidates closer in time than this are ambiguous.
const TIE: Duration = Duration::from_millis(20);
/// Residual, in window points, above which a pair disagrees with the fit.
pub const TOL: f64 = 12.0;
/// Pairs needed before the fit is trusted: three always fit exactly and prove nothing.
pub const NEEDED: usize = 4;
const KEEP: usize = 16;
/// Consecutive disagreeing pairs that mean the window moved.
const MOVED_AFTER: usize = 2;

#[derive(Debug, Clone, Copy)]
struct Down {
    at: Instant,
    pos: Point,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fitted {
    pub map: Affine,
    pub rms: f64,
    pub pairs: usize,
}

#[derive(Debug, Default)]
pub struct Calibrator {
    window: Vec<Down>,
    device: Vec<Down>,
    pairs: VecDeque<Pair>,
    suspects: Vec<Pair>,
    fitted: Option<Fitted>,
    /// The fit came from settings and fewer than [`NEEDED`] fresh pairs back it yet.
    restored: bool,
    /// A restored fit was dropped because touches disagreed with it; cleared by the reader.
    pub rejected: bool,
    /// Why the last fit was dropped, for the readout.
    pub dropped: Option<&'static str>,
    /// A fit that was playing was found wrong and dropped: why, until a new one is learned.
    pub recalibrating: Option<&'static str>,
    pub paired: u64,
    pub skipped: u64,
}

impl Calibrator {
    pub fn fitted(&self) -> Option<&Fitted> {
        self.fitted.as_ref()
    }

    pub fn pair_count(&self) -> usize {
        self.pairs.len()
    }

    pub fn restored(&self) -> bool {
        self.restored
    }

    /// Starts from a fit learned earlier in the same geometry. It plays at once, is kept
    /// while fresh taps agree, and is dropped by two disagreeing ones.
    pub fn restore(&mut self, map: Affine, rms: f64) {
        self.invalidate("restored");
        self.dropped = None;
        self.fitted = Some(Fitted { map, rms, pairs: 0 });
        self.restored = true;
    }

    pub fn window_down(&mut self, at: Instant, pos: Point) {
        self.window.push(Down { at, pos });
    }

    pub fn device_down(&mut self, at: Instant, pos: Point) {
        self.device.push(Down { at, pos });
    }

    pub fn invalidate(&mut self, why: &'static str) {
        if self.fitted.is_some() || !self.pairs.is_empty() {
            self.dropped = Some(why);
        }
        self.fitted = None;
        self.restored = false;
        self.pairs.clear();
        self.suspects.clear();
        self.window.clear();
        self.device.clear();
    }

    /// Pairs what can be paired unambiguously and forgets downs too old to ever pair.
    pub fn settle(&mut self, now: Instant) {
        let mut wi = 0;
        while wi < self.window.len() {
            let w = self.window[wi];
            let cands: Vec<usize> = (0..self.device.len()).filter(|&di| in_window(w.at, self.device[di].at)).collect();
            let pick = match cands.len() {
                0 => None,
                1 => self.by_place(&cands, w.pos).or_else(|| {
                    let d = self.device[cands[0]];
                    let rivals = self.window.iter().filter(|o| in_window(o.at, d.at)).count();
                    (rivals == 1).then_some(cands[0])
                }),
                _ => self.by_place(&cands, w.pos).or_else(|| self.by_time(&cands, w.at)),
            };
            match pick {
                Some(di) => {
                    let d = self.device.remove(di);
                    self.window.remove(wi);
                    self.add(Pair { device: d.pos, window: w.pos });
                }
                None if cands.is_empty() && now.duration_since(w.at) <= EARLY => wi += 1,
                None if cands.is_empty() => {
                    self.window.remove(wi);
                }
                None => {
                    self.skipped += 1;
                    for di in cands.into_iter().rev() {
                        self.device.remove(di);
                    }
                    self.window.remove(wi);
                }
            }
        }
        self.device.retain(|d| now.duration_since(d.at) <= LATE);
    }

    fn by_time(&self, cands: &[usize], at: Instant) -> Option<usize> {
        let gap = |di: usize| {
            let d = self.device[di].at;
            if d > at { d - at } else { at - d }
        };
        let mut sorted = cands.to_vec();
        sorted.sort_by_key(|&di| gap(di));
        (gap(sorted[1]) - gap(sorted[0]) >= TIE).then_some(sorted[0])
    }

    fn by_place(&self, cands: &[usize], pos: Point) -> Option<usize> {
        let f = self.fitted.as_ref()?;
        let err = |di: usize| residual(&f.map, &Pair { device: self.device[di].pos, window: pos });
        let mut sorted = cands.to_vec();
        sorted.sort_by(|a, b| err(*a).total_cmp(&err(*b)));
        let best = err(sorted[0]);
        let second = sorted.get(1).map_or(f64::INFINITY, |&di| err(di));
        (best <= TOL && second > 3.0 * TOL).then_some(sorted[0])
    }

    /// The fit in use is wrong: forget it, here and in the settings, and learn afresh.
    pub fn drop_fit(&mut self, why: &'static str) {
        self.rejected = true;
        self.invalidate(why);
        self.recalibrating = Some(why);
    }

    pub fn add(&mut self, pair: Pair) {
        self.paired += 1;
        if let Some(f) = &self.fitted
            && residual(&f.map, &pair) > TOL
        {
            self.suspects.push(pair);
            if self.suspects.len() >= MOVED_AFTER {
                let fresh = std::mem::take(&mut self.suspects);
                if self.restored {
                    self.drop_fit("the saved fit did not match");
                } else {
                    self.invalidate("touches stopped matching (window moved?)");
                }
                self.pairs.extend(fresh);
                self.refit();
            }
            return;
        }
        self.suspects.clear();
        self.pairs.push_back(pair);
        while self.pairs.len() > KEEP {
            self.pairs.pop_front();
        }
        self.refit();
    }

    fn refit(&mut self) {
        if self.restored {
            if let Some(f) = self.fitted.as_mut() {
                f.pairs = self.pairs.len();
            }
            if self.pairs.len() < NEEDED {
                return;
            }
            match fit_robust(&self.pairs.iter().copied().collect::<Vec<_>>(), TOL, NEEDED) {
                Some(r) if r.kept.len() >= NEEDED => self.restored = false,
                _ => return,
            }
        }
        let pairs: Vec<Pair> = self.pairs.iter().copied().collect();
        let had = self.fitted.is_some();
        self.fitted = fit_robust(&pairs, TOL, NEEDED).map(|r| {
            if r.kept.len() < pairs.len() {
                self.pairs = r.kept.iter().map(|&i| pairs[i]).collect();
            }
            Fitted { map: r.map, rms: r.rms, pairs: r.kept.len() }
        });
        if had && self.fitted.is_none() {
            self.dropped = Some("touches stopped matching");
        }
        if self.fitted.is_some() {
            self.recalibrating = None;
        }
    }
}

fn in_window(window_at: Instant, device_at: Instant) -> bool {
    if window_at >= device_at { window_at - device_at <= LATE } else { device_at - window_at <= EARLY }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn truth() -> Affine {
        Affine { row_x: [0.0, 1280.0, -20.0], row_y: [-800.0, 0.0, 790.0] }
    }

    const SPOTS: [Point; 6] = [[0.15, 0.2], [0.8, 0.25], [0.5, 0.75], [0.25, 0.8], [0.7, 0.6], [0.4, 0.4]];

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn tap(c: &mut Calibrator, t0: Instant, at: u64, dev: Point, map: &Affine) {
        c.device_down(ms(t0, at), dev);
        c.window_down(ms(t0, at + 12), map.apply(dev));
        c.settle(ms(t0, at + 16));
    }

    #[test]
    fn single_taps_calibrate_after_four_pairs() {
        let t0 = Instant::now();
        let mut c = Calibrator::default();
        let m = truth();
        for (i, s) in SPOTS[..3].iter().enumerate() {
            tap(&mut c, t0, i as u64 * 500, *s, &m);
        }
        assert_eq!(c.pair_count(), 3);
        assert!(c.fitted().is_none());
        tap(&mut c, t0, 1500, SPOTS[3], &m);
        let f = c.fitted().unwrap();
        assert!(f.rms < 1e-6, "{f:?}");
        let p = f.map.apply([0.9, 0.1]);
        let q = m.apply([0.9, 0.1]);
        assert!((p[0] - q[0]).abs() < 1e-6 && (p[1] - q[1]).abs() < 1e-6);
    }

    #[test]
    fn a_window_down_waits_for_a_late_device_down() {
        let t0 = Instant::now();
        let mut c = Calibrator::default();
        c.window_down(ms(t0, 0), [10.0, 10.0]);
        c.settle(ms(t0, 5));
        c.device_down(ms(t0, 20), [0.1, 0.1]);
        c.settle(ms(t0, 25));
        assert_eq!(c.pair_count(), 1);
    }

    #[test]
    fn a_device_down_with_no_window_twin_expires() {
        let t0 = Instant::now();
        let mut c = Calibrator::default();
        c.device_down(ms(t0, 0), [0.1, 0.1]);
        c.settle(ms(t0, 400));
        c.window_down(ms(t0, 410), [10.0, 10.0]);
        c.settle(ms(t0, 500));
        assert_eq!(c.pair_count(), 0);
    }

    #[test]
    fn a_chord_before_calibration_is_skipped_not_guessed() {
        let t0 = Instant::now();
        let mut c = Calibrator::default();
        let m = truth();
        c.device_down(ms(t0, 0), SPOTS[0]);
        c.device_down(ms(t0, 8), SPOTS[1]);
        c.window_down(ms(t0, 16), m.apply(SPOTS[1]));
        c.window_down(ms(t0, 16), m.apply(SPOTS[0]));
        c.settle(ms(t0, 20));
        assert_eq!(c.pair_count(), 0);
        assert!(c.skipped >= 1);
    }

    #[test]
    fn once_fitted_a_chord_pairs_by_place() {
        let t0 = Instant::now();
        let mut c = Calibrator::default();
        let m = truth();
        for (i, s) in SPOTS[..4].iter().enumerate() {
            tap(&mut c, t0, i as u64 * 500, *s, &m);
        }
        let before = c.paired;
        c.device_down(ms(t0, 3000), SPOTS[4]);
        c.device_down(ms(t0, 3005), SPOTS[5]);
        c.window_down(ms(t0, 3016), m.apply(SPOTS[5]));
        c.window_down(ms(t0, 3016), m.apply(SPOTS[4]));
        c.settle(ms(t0, 3020));
        assert_eq!(c.paired, before + 2);
        assert!(c.fitted().unwrap().rms < 1e-6);
    }

    #[test]
    fn a_flam_whose_window_downs_share_a_frame_keeps_the_fit() {
        let t0 = Instant::now();
        let mut c = Calibrator::default();
        let m = truth();
        for (i, s) in SPOTS[..4].iter().enumerate() {
            tap(&mut c, t0, i as u64 * 500, *s, &m);
        }
        let before = c.paired;
        c.device_down(ms(t0, 3000), SPOTS[4]);
        c.device_down(ms(t0, 3025), SPOTS[5]);
        c.window_down(ms(t0, 3030), m.apply(SPOTS[4]));
        c.window_down(ms(t0, 3030), m.apply(SPOTS[5]));
        c.settle(ms(t0, 3032));
        assert_eq!(c.paired, before + 2);
        let f = c.fitted().unwrap();
        assert!(f.rms < 1e-6);
        assert_eq!(c.dropped, None);
    }

    #[test]
    fn a_moved_window_drops_the_fit_and_relearns() {
        let t0 = Instant::now();
        let mut c = Calibrator::default();
        let m = truth();
        for (i, s) in SPOTS[..4].iter().enumerate() {
            tap(&mut c, t0, i as u64 * 500, *s, &m);
        }
        let moved = Affine { row_x: [0.0, 1280.0, -220.0], row_y: [-800.0, 0.0, 690.0] };
        tap(&mut c, t0, 3000, SPOTS[4], &moved);
        assert!(c.fitted().is_some(), "one stray pair is an outlier, not a move");
        tap(&mut c, t0, 3500, SPOTS[5], &moved);
        assert!(c.fitted().is_none());
        assert!(c.dropped.unwrap().contains("moved"));
        tap(&mut c, t0, 4000, SPOTS[0], &moved);
        tap(&mut c, t0, 4500, SPOTS[1], &moved);
        let f = c.fitted().unwrap();
        assert!(f.rms < 1e-6);
    }

    #[test]
    fn an_outlier_does_not_poison_the_fit() {
        let t0 = Instant::now();
        let mut c = Calibrator::default();
        let m = truth();
        for (i, s) in SPOTS[..4].iter().enumerate() {
            tap(&mut c, t0, i as u64 * 500, *s, &m);
        }
        c.add(Pair { device: SPOTS[4], window: [3.0, 3.0] });
        tap(&mut c, t0, 3000, SPOTS[5], &m);
        let f = c.fitted().unwrap();
        assert!(f.rms < 1e-6);
        assert_eq!(c.pair_count(), 5);
    }

    #[test]
    fn a_restored_fit_holds_while_taps_agree_until_fresh_pairs_replace_it() {
        let t0 = Instant::now();
        let mut c = Calibrator::default();
        let m = truth();
        c.restore(m, 0.5);
        assert!(c.restored() && c.fitted().is_some());
        for (i, s) in SPOTS[..3].iter().enumerate() {
            tap(&mut c, t0, i as u64 * 500, *s, &m);
            assert!(c.fitted().is_some(), "agreeing tap {i} keeps the saved fit");
            assert!(c.restored());
        }
        tap(&mut c, t0, 1500, SPOTS[3], &m);
        assert!(!c.restored(), "four fresh pairs take over");
        assert!(c.fitted().unwrap().rms < 1e-6);
        assert!(!c.rejected);
    }

    #[test]
    fn two_disagreeing_taps_reject_a_restored_fit() {
        let t0 = Instant::now();
        let mut c = Calibrator::default();
        let moved = Affine { row_x: [0.0, 1280.0, -220.0], row_y: [-800.0, 0.0, 690.0] };
        c.restore(truth(), 0.5);
        tap(&mut c, t0, 0, SPOTS[0], &moved);
        assert!(c.fitted().is_some(), "one stray tap is not enough");
        tap(&mut c, t0, 500, SPOTS[1], &moved);
        assert!(c.fitted().is_none());
        assert!(c.rejected && !c.restored());
        assert_eq!(c.pair_count(), 2, "the disagreeing taps start the new fit");
        assert_eq!(c.dropped, Some("the saved fit did not match"));
        assert_eq!(c.recalibrating, c.dropped);
    }

    #[test]
    fn invalidation_forgets_everything() {
        let t0 = Instant::now();
        let mut c = Calibrator::default();
        let m = truth();
        for (i, s) in SPOTS[..4].iter().enumerate() {
            tap(&mut c, t0, i as u64 * 500, *s, &m);
        }
        c.invalidate("window resized");
        assert!(c.fitted().is_none());
        assert_eq!(c.pair_count(), 0);
        assert_eq!(c.dropped, Some("window resized"));
    }
}
