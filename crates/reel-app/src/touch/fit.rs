//! Affine maps from normalised touchscreen coordinates (0..1 on each device axis) to window points.

pub type Point = [f64; 2];

/// Device points closer to a line than this (in normalised units) cannot fix an affine map.
pub const MIN_SPREAD: f64 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub row_x: [f64; 3],
    pub row_y: [f64; 3],
}

impl Affine {
    #[cfg(test)]
    pub const IDENTITY: Affine = Affine { row_x: [1.0, 0.0, 0.0], row_y: [0.0, 1.0, 0.0] };

    pub fn apply(&self, p: Point) -> Point {
        let [a, b, c] = self.row_x;
        let [d, e, f] = self.row_y;
        [a * p[0] + b * p[1] + c, d * p[0] + e * p[1] + f]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FitError {
    TooFew,
    Collinear,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair {
    pub device: Point,
    pub window: Point,
}

fn dist(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub fn residual(map: &Affine, p: &Pair) -> f64 {
    dist(map.apply(p.device), p.window)
}

pub fn rms(map: &Affine, pairs: &[Pair]) -> f64 {
    if pairs.is_empty() {
        return 0.0;
    }
    let sum: f64 = pairs.iter().map(|p| residual(map, p).powi(2)).sum();
    (sum / pairs.len() as f64).sqrt()
}

/// The thinnest spread of the device points: the standard deviation along their narrowest direction.
pub fn spread(pairs: &[Pair]) -> f64 {
    let n = pairs.len() as f64;
    if pairs.is_empty() {
        return 0.0;
    }
    let mx = pairs.iter().map(|p| p.device[0]).sum::<f64>() / n;
    let my = pairs.iter().map(|p| p.device[1]).sum::<f64>() / n;
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for p in pairs {
        let (dx, dy) = (p.device[0] - mx, p.device[1] - my);
        sxx += dx * dx;
        syy += dy * dy;
        sxy += dx * dy;
    }
    let (sxx, syy, sxy) = (sxx / n, syy / n, sxy / n);
    let half = (sxx + syy) / 2.0;
    let lmin = half - (((sxx - syy) / 2.0).powi(2) + sxy * sxy).sqrt();
    lmin.max(0.0).sqrt()
}

/// Least-squares affine map from device to window points.
pub fn fit(pairs: &[Pair]) -> Result<Affine, FitError> {
    if pairs.len() < 3 {
        return Err(FitError::TooFew);
    }
    if spread(pairs) < MIN_SPREAD {
        return Err(FitError::Collinear);
    }
    let n = pairs.len() as f64;
    let mean = |f: &dyn Fn(&Pair) -> f64| pairs.iter().map(f).sum::<f64>() / n;
    let (mx, my) = (mean(&|p| p.device[0]), mean(&|p| p.device[1]));
    let (mu, mv) = (mean(&|p| p.window[0]), mean(&|p| p.window[1]));
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    let (mut sxu, mut syu, mut sxv, mut syv) = (0.0, 0.0, 0.0, 0.0);
    for p in pairs {
        let (x, y) = (p.device[0] - mx, p.device[1] - my);
        let (u, v) = (p.window[0] - mu, p.window[1] - mv);
        sxx += x * x;
        syy += y * y;
        sxy += x * y;
        sxu += x * u;
        syu += y * u;
        sxv += x * v;
        syv += y * v;
    }
    let det = sxx * syy - sxy * sxy;
    let solve = |bx: f64, by: f64| ((bx * syy - by * sxy) / det, (by * sxx - bx * sxy) / det);
    let (a, b) = solve(sxu, syu);
    let (d, e) = solve(sxv, syv);
    Ok(Affine { row_x: [a, b, mu - a * mx - b * my], row_y: [d, e, mv - d * mx - e * my] })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Robust {
    pub map: Affine,
    pub rms: f64,
    /// Indices into the input that the fit kept.
    pub kept: Vec<usize>,
}

/// Fits, then drops the worst pair while any residual exceeds `tol`, never going below `min_kept`.
pub fn fit_robust(pairs: &[Pair], tol: f64, min_kept: usize) -> Option<Robust> {
    let mut kept: Vec<usize> = (0..pairs.len()).collect();
    loop {
        let set: Vec<Pair> = kept.iter().map(|&i| pairs[i]).collect();
        if set.len() < min_kept.max(3) {
            return None;
        }
        let map = fit(&set).ok()?;
        let (worst, err) = set
            .iter()
            .enumerate()
            .map(|(i, p)| (i, residual(&map, p)))
            .fold((0, 0.0), |acc, x| if x.1 > acc.1 { x } else { acc });
        if err <= tol {
            return Some(Robust { rms: rms(&map, &set), map, kept });
        }
        kept.remove(worst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEV: [Point; 6] = [[0.1, 0.1], [0.9, 0.15], [0.5, 0.5], [0.2, 0.85], [0.8, 0.9], [0.35, 0.6]];

    fn pairs(map: &Affine) -> Vec<Pair> {
        DEV.iter().map(|&d| Pair { device: d, window: map.apply(d) }).collect()
    }

    fn close(a: &Affine, b: &Affine, eps: f64) -> bool {
        a.row_x.iter().chain(&a.row_y).zip(b.row_x.iter().chain(&b.row_y)).all(|(x, y)| (x - y).abs() < eps)
    }

    fn check(truth: Affine) {
        let got = fit(&pairs(&truth)).unwrap();
        assert!(close(&got, &truth, 1e-9), "{got:?} != {truth:?}");
    }

    #[test]
    fn identity() {
        check(Affine::IDENTITY);
    }

    #[test]
    fn quarter_turns() {
        let (w, h) = (1280.0, 800.0);
        check(Affine { row_x: [0.0, w, 0.0], row_y: [-h, 0.0, h] });
        check(Affine { row_x: [-w, 0.0, w], row_y: [0.0, -h, h] });
        check(Affine { row_x: [0.0, -w, w], row_y: [h, 0.0, 0.0] });
    }

    #[test]
    fn flips() {
        check(Affine { row_x: [-900.0, 0.0, 900.0], row_y: [0.0, 700.0, 0.0] });
        check(Affine { row_x: [900.0, 0.0, 0.0], row_y: [0.0, -700.0, 700.0] });
    }

    #[test]
    fn scale_and_offset_put_the_window_anywhere_on_screen() {
        check(Affine { row_x: [0.0, 1920.0, -310.0], row_y: [-1200.0, 0.0, 1077.5] });
    }

    #[test]
    fn noisy_pairs_fit_within_the_noise() {
        let truth = Affine { row_x: [0.0, 1280.0, -40.0], row_y: [-800.0, 0.0, 760.0] };
        let mut ps = pairs(&truth);
        let noise = [0.8, -1.1, 0.4, 1.3, -0.6, -0.9];
        for (p, n) in ps.iter_mut().zip(noise) {
            p.window[0] += n;
            p.window[1] -= n * 0.7;
        }
        let got = fit(&ps).unwrap();
        assert!(rms(&got, &ps) < 1.5);
        for d in DEV {
            assert!(dist(got.apply(d), truth.apply(d)) < 2.0);
        }
    }

    #[test]
    fn collinear_and_too_few_pairs_are_refused() {
        let line: Vec<Pair> = (0..5)
            .map(|i| {
                let t = i as f64 / 4.0;
                Pair { device: [t, 0.5 + t * 0.001], window: [t * 100.0, 3.0] }
            })
            .collect();
        assert_eq!(fit(&line), Err(FitError::Collinear));
        assert_eq!(fit(&line[..2]), Err(FitError::TooFew));
        let same: Vec<Pair> = (0..4).map(|_| Pair { device: [0.3, 0.3], window: [1.0, 1.0] }).collect();
        assert_eq!(fit(&same), Err(FitError::Collinear));
    }

    #[test]
    fn one_mispaired_touch_is_dropped() {
        let truth = Affine { row_x: [0.0, 1280.0, 0.0], row_y: [-800.0, 0.0, 800.0] };
        let mut ps = pairs(&truth);
        ps[2].window = [40.0, 30.0];
        let r = fit_robust(&ps, 12.0, 4).unwrap();
        assert!(!r.kept.contains(&2));
        assert_eq!(r.kept.len(), 5);
        assert!(r.rms < 1e-6);
        assert!(close(&r.map, &truth, 1e-6));
    }

    #[test]
    fn a_fit_that_needs_too_many_drops_is_refused() {
        let truth = Affine::IDENTITY;
        let mut ps = pairs(&truth)[..4].to_vec();
        ps[0].window = [500.0, 500.0];
        assert!(fit_robust(&ps, 12.0, 4).is_none(), "three pairs always fit exactly, so they prove nothing");
    }
}
