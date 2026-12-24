//! The Rust with its sums with fractions in 64 bits, as Bravo's are.

pub type Real = f64;
pub const PI: f64 = core::f64::consts::PI;
pub fn root(v: f64) -> f64 {
    v.max(0.0).sqrt()
}
#[path = "smooth.rs"]
#[allow(dead_code)]
pub mod smooth;
#[path = "hid.rs"]
#[allow(dead_code)]
pub mod hid;
#[path = "pstouch.rs"]
#[allow(dead_code)]
pub mod pstouch;
