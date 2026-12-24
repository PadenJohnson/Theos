//! The Rust as it was, its sums with fractions in 32 bits.

pub type Real = f32;
pub const PI: f32 = core::f32::consts::PI;
/// (A square root by Newton's method, as it had.)
pub fn root(v: f32) -> f32 {
    if v <= 0.0 {
        return 0.0;
    }
    let mut r = f32::from_bits((v.to_bits() >> 1) + 0x1FBD_1DF5);
    for _ in 0..3 {
        r = 0.5 * (r + v / r);
    }
    r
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
