//! Movement that takes the same time on every screen: each step is the exact solution for the time that passed, not a fixed share per frame.

/// A spring with a slight overshoot.
#[derive(Clone, Copy, Debug)]
pub struct Spring { pub x: f32, v: f32, w: f32, z: f32 }

impl Spring {
    /// `w` sets the pace (about 6 / w seconds to arrive), `z` below 1 the overshoot.
    pub const fn new(x: f32, w: f32, z: f32) -> Spring { Spring { x, v: 0.0, w, z } }
    /// True while it moves.
    /// A push, in units a second.
    pub fn kick(&mut self, v: f32) { self.v += v; }
    pub fn step(&mut self, to: f32, dt: f32) -> bool {
        if self.x == to && self.v == 0.0 { return false; }
        let (a, d) = (self.z * self.w, self.x - to);
        let wd = self.w * (1.0 - self.z * self.z).max(1e-4).sqrt();
        let (e, (s, c)) = ((-a * dt).exp(), (wd * dt).sin_cos());
        let b = (self.v + a * d) / wd;
        self.x = to + e * (d * c + b * s);
        self.v = e * (self.v * c - (a * b + d * wd) * s);
        if (self.x - to).abs() < 0.0015 && self.v.abs() < 0.03 { (self.x, self.v) = (to, 0.0); }
        true
    }
}

thread_local!(static PACE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) });
/// How fast everything moves, by the choice in the settings; below 1 is slower.
pub fn pace() -> f32 { PACE.get() }
pub fn set_pace(p: f32) { PACE.set(p); }

/// Steps in a second of a movement that is worked out ahead.
const FINE: f32 = 120.0;
/// Works a movement out to its end, for the compositor to play: then nothing that keeps this program busy can hold it up.
/// `f` moves on by the time given, returns the values, and false once it rests.
pub fn ahead<const N: usize>(from: [f32; N], mut f: impl FnMut(f32) -> ([f32; N], bool)) -> [Vec<f32>; N] {
    let mut l = from.map(|x| vec![x]);
    for _ in 0..240 {
        let (v, on) = f(1.0 / FINE);
        for (l, x) in l.iter_mut().zip(v) { l.push(x); }
        if !on { break; }
    }
    l
}
/// How long such a movement plays, at the chosen pace.
pub fn lasts(l: &[f32]) -> f32 { (l.len() - 1) as f32 / FINE / pace() }

/// Time until the next picture, from what really passed. The clock wobbles by some milliseconds, pictures do not:
/// they come at whole multiples of the screen's period. Counting wobble as movement is what looks like trembling.
pub fn frame_time(passed: f32, period: f32) -> f32 {
    if !(0.002..0.05).contains(&period) { return passed.min(0.05); }
    ((passed / period).round().max(1.0) * period).min(0.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    const RATES: [f32; 6] = [30.0, 60.0, 90.0, 120.0, 144.0, 165.0];
    #[test]
    fn a_spring_is_in_the_same_place_on_every_screen() {
        for t in [0.1f32, 0.2, 0.3] {
            let at: Vec<f32> = RATES.iter().map(|hz| { let mut s = Spring::new(0.0, 22.0, 0.85); for _ in 0..(t * hz).round() as i32 { s.step(1.0, t / (t * hz).round()); } s.x }).collect();
            assert!(at.iter().all(|x| (x - at[0]).abs() < 0.002), "{t}: {at:?}");
        }
    }
    #[test]
    fn a_spring_arrives_and_rests() {
        let mut s = Spring::new(0.0, 22.0, 0.85);
        let (mut n, mut top) = (0, 0.0f32);
        while s.step(1.0, 1.0 / 144.0) { n += 1; top = top.max(s.x); assert!(n < 144, "still moving after a second"); }
        assert_eq!(s.x, 1.0);
        assert!(top > 1.0 && top < 1.02, "{top}");
    }
    #[test]
    fn worked_out_ahead_it_ends_where_it_should() {
        let mut s = Spring::new(0.0, 24.0, 0.8);
        let [l] = ahead([0.0], |dt| { let on = s.step(1.0, dt); ([s.x], on) });
        assert!(l[0] == 0.0 && *l.last().unwrap() == 1.0 && l.len() < 120 && lasts(&l) < 1.0);
    }
    #[test]
    fn frames_count_whole_periods() {
        for hz in RATES {
            let p = 1.0 / hz;
            assert!((frame_time(p * 1.3, p) - p).abs() < 1e-6 && (frame_time(p * 0.4, p) - p).abs() < 1e-6 && (frame_time(p * 2.1, p) - (2.0 * p).min(0.1)).abs() < 1e-6, "{hz}");
        }
        assert_eq!(frame_time(0.01, 0.0), 0.01);
    }
}
