//! The smoothing of a finger's place (`src/math/smooth.rs`), of `Real` (`hid.rs` beside this says
//! why).

use super::{root as sqrt, Real};

/// The 1€ filter for a point.
#[derive(Clone, Copy, Debug, Default)]
pub struct OneEuro {
    /// The cut-off when still (Hz): lower is steadier.
    pub min_cutoff: Real,
    /// How much the cut-off rises with speed (Hz per unit a second): higher lags less.
    pub beta: Real,
    /// The cut-off for the speed itself (Hz).
    pub d_cutoff: Real,
    p: Option<(Real, Real)>,
    speed: Real,
}

/// How much of a new reading a low-pass filter with this cut-off takes after `dt` seconds.
#[inline]
fn alpha(cutoff: Real, dt: Real) -> Real {
    let tau = 1.0 / (2.0 * super::PI * cutoff.max(1e-3));
    1.0 / (1.0 + tau / dt.max(1e-4))
}

impl OneEuro {
    pub const fn new(min_cutoff: Real, beta: Real) -> OneEuro {
        OneEuro { min_cutoff, beta, d_cutoff: 1.0, p: None, speed: 0.0 }
    }

    /// Start again (a finger lifted): the next point is taken as it is.
    pub fn reset(&mut self) {
        self.p = None;
        self.speed = 0.0;
    }

    /// The smoothed point, if there is one.
    pub fn value(&self) -> Option<(Real, Real)> {
        self.p
    }

    /// A new reading `dt` seconds after the last: the smoothed point.
    pub fn filter(&mut self, x: Real, y: Real, dt: Real) -> (Real, Real) {
        let Some((px, py)) = self.p else {
            self.p = Some((x, y));
            return (x, y);
        };
        let dt = dt.max(1e-4);
        // The speed (smoothed itself, so one jumpy reading doesn't open the filter).
        let (dx, dy) = (x - px, y - py);
        let raw = sqrt(dx * dx + dy * dy) / dt;
        self.speed += alpha(self.d_cutoff, dt) * (raw - self.speed);
        let a = alpha(self.min_cutoff + self.beta * self.speed, dt);
        let p = (px + a * dx, py + a * dy);
        self.p = Some(p);
        p
    }
}

/// A margin a point can wobble in without moving what follows it (a circle dragged along by
/// the point, as libinput does for touchpads): within `r` of the circle's centre nothing
/// moves; beyond, the centre follows by what's over. Jitter smaller than `r` is gone; a real
/// move loses only `r` where it starts or turns back.
#[derive(Clone, Copy, Debug, Default)]
pub struct Margin {
    pub r: Real,
    c: Option<(Real, Real)>,
}

impl Margin {
    pub const fn new(r: Real) -> Margin {
        Margin { r, c: None }
    }

    pub fn reset(&mut self) {
        self.c = None;
    }

    /// Where the centre is, if anywhere yet.
    pub fn value(&self) -> Option<(Real, Real)> {
        self.c
    }

    /// The point now: where the centre is.
    pub fn follow(&mut self, x: Real, y: Real) -> (Real, Real) {
        let Some((cx, cy)) = self.c else {
            self.c = Some((x, y));
            return (x, y);
        };
        let (dx, dy) = (x - cx, y - cy);
        let d = sqrt(dx * dx + dy * dy);
        let c = if d > self.r { (cx + dx * (1.0 - self.r / d), cy + dy * (1.0 - self.r / d)) } else { (cx, cy) };
        self.c = Some(c);
        c
    }
}

