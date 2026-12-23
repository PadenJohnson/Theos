//! A shader written in Bravo held to the Rust it stands for, inside Theos: for the kernel's
//! boot option `selftest=shade` and, where apps run, for the Terminal's `selftest`.
//!
//! `g3d/shaders/lit.bravo` is made into instructions by this Theos's own Bravo
//! (`bravo/shade.rs`) and worked out by this processor (`g3d/shade.rs`), and three solids
//! are drawn with it and with the 3D core's lit shader written in Rust: every dot's colour
//! and depth has to be the same, the dots a run at a time and one at a time. Where there's
//! somewhere to put machine code (an app has: `theos_app::code`) and a code maker for this
//! processor (`g3d/makers`, written in Bravo), the same pictures are drawn again by the
//! processor's own code, which has to give what the instructions worked out give.
//!
//! What's said ends with two sums: of the pictures (which the 3D core's own sums go into
//! as well), the same on every computer; and of the dot's stage alone on dots that are the
//! same everywhere, bit by bit, which is one of two: on a PC Theos's kernel has the
//! processor take numbers too small to be normal as nought (`cpu::tiny_as_zero`), where
//! apps there, and everything on ARM, keep them, and the lit shader's highlight goes that
//! small (`tools/g3dtest shade` works out both sums on one computer). No dot's colour
//! differs.

use alloc::format;
use alloc::string::String;
use alloc::vec;

use crate::bravo;
use crate::bravo::run::{Items, Limits, Value};
use crate::bravo::share::Counted;
use crate::g3d;
use crate::g3d::math::Mat4;
use crate::g3d::mesh::Mesh;
use crate::g3d::shade::{Drawn, Program};
use crate::g3d::{Lit, Pipeline, Shader, Target, Viewport};

const SPACE: &str = include_str!("g3d/shaders/space.bravo");
const LIT: &str = include_str!("g3d/shaders/lit.bravo");

/// Whoever runs the code maker: it asks for nothing and shows nothing.
struct Nobody;

impl bravo::run::Host for Nobody {
    fn show(&mut self, _line: &str) {}
}

/// The code maker for the processor this is built for, checked and ready to be asked (none:
/// there isn't one for it yet).
fn maker() -> Option<bravo::code::Code> {
    #[cfg(target_arch = "aarch64")]
    {
        bravo::compile(include_str!("g3d/makers/arm64.bravo")).ok()
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        None
    }
}

/// `room`: where machine code can be put to be run (what it's handed, and where it then
/// is), if anywhere. `turns`: how many ways each of the three solids is turned (1 to 3:
/// an app does this in one go of its own, which mustn't be long on a slow computer).
pub fn check(mut room: Option<&mut dyn FnMut(&[u8]) -> Option<usize>>, turns: usize) -> Result<String, String> {
    let (shader, _) = bravo::shader(LIT, "lit", &mut |file| if file == "space" { Ok(String::from(SPACE)) } else { Err(String::from("there's no such file here")) }).map_err(|problems| format!("{}", problems[0]))?;
    let program = Program::read(&shader.words).map_err(String::from)?;
    // The same shader with code of the processor's own, where there's somewhere to put
    // some and a code maker for this processor (`g3d/makers`, written in Bravo).
    let mut quick = Program::read(&shader.words).map_err(String::from)?;
    let mut bytes = 0;
    if let (Some(room), Some(maker)) = (room.as_mut(), maker()) {
        for stage in [&mut quick.corner, &mut quick.dot] {
            let (placed, places) = stage.placed();
            let args = vec![Value::List(Counted::new(Items(placed.iter().map(|n| Value::Whole(*n)).collect()))), Value::Whole(places as i64)];
            let code = match bravo::run::call(&maker, "made", args, &mut Nobody, Limits::default()) {
                Ok(Value::Bytes(code)) => code.0.clone(),
                Ok(_) => return Err(String::from("the code maker gave something that isn't bytes")),
                Err(stopped) => return Err(format!("the code maker stopped at line {}: {}", stopped.line, stopped.message)),
            };
            if code.is_empty() {
                return Err(String::from("the code maker made nothing for the lit shader"));
            }
            let at = room(&code).ok_or("there was nowhere to put the processor's own code")?;
            // SAFETY: what this check is for: the code is held to the working out, below.
            unsafe { stage.set_made(core::mem::transmute::<usize, g3d::shade::Made>(at)) };
            bytes += code.len();
        }
    }
    let (w, h) = (160usize, 120usize);
    let sum_in = |sum: &mut u64, words: &[u32]| {
        for word in words {
            *sum = (*sum ^ *word as u64).wrapping_mul(0x100_0000_01b3);
        }
    };
    let (mut pictures, mut dots, mut sum) = (0, 0usize, 0xcbf2_9ce4_8422_2325u64);
    for mesh in [Mesh::cube(), Mesh::sphere(16, 32), Mesh::torus(0.7, 0.3, 32, 16)] {
        for (k, angle) in [0.3f32, 1.1, 2.6].into_iter().enumerate().take(turns.clamp(1, 3)) {
            let (mid, radius) = mesh.bounds();
            let model = Mat4::rotate_y(angle).mul(&Mat4::rotate_x(angle * 0.6)).mul(&Mat4::scale([1.0 / radius; 3])).mul(&Mat4::translate([-mid[0], -mid[1], -mid[2]]));
            let eye = [0.0, 0.0, 3.2];
            let mvp = Mat4::perspective(0.7, w as f32 / h as f32, 0.5, 20.0).mul(&Mat4::look_at(eye, [0.0; 3], [0.0, 1.0, 0.0])).mul(&model);
            let lit = Lit { mvp, model, normals: model, light: g3d::math::normalize([0.4, 0.7, 0.6]), eye, colour: [0.9, 0.55, 0.2], texture: None, ambient: 0.25, shine: if k == 1 { 0.0 } else { 0.5 } };
            let mut given = vec![0.0f32; shader.given_len];
            for (name, numbers) in [("to_screen", lit.mvp.0.concat()), ("to_world", lit.model.0.concat()), ("facings", lit.normals.0.concat()), ("light", lit.light.to_vec()), ("eye", lit.eye.to_vec()), ("colour", lit.colour.to_vec()), ("ambient", vec![lit.ambient]), ("shine", vec![lit.shine]), ("pictured", vec![0.0])] {
                let at = shader.given_at(name).filter(|at| at.len() == numbers.len()).ok_or_else(|| format!("the lit shader has no `{}` of {} numbers", name, numbers.len()))?;
                given[at].copy_from_slice(&numbers);
            }
            let drawn = Drawn::new(&program, &given, &[]).ok_or("the lit shader wants another count of numbers")?;
            let draw = |shader: &dyn Fn(&mut Target, &Viewport)| {
                let (mut colour, mut depth) = (vec![0xFF00_0000u32; w * h], vec![1.0f32; w * h]);
                let mut target = Target::new(w, h, &mut colour, Some(&mut depth));
                let all = Viewport::whole(&target);
                shader(&mut target, &all);
                (colour, depth)
            };
            fn with<S: Shader<Vertex = g3d::mesh::Vertex>>(s: &S, mesh: &Mesh, target: &mut Target, all: &Viewport) {
                g3d::draw(target, all, &Pipeline::SOLID, s, &mesh.vertices, Some(&mesh.indices));
            }
            // A dot at a time, both ways: the same sums on the same numbers.
            g3d::use_runs(false);
            let rust = draw(&|t, v| with(&lit, &mesh, t, v));
            let bravo = draw(&|t, v| with(&drawn, &mesh, t, v));
            g3d::use_runs(true);
            let runs = draw(&|t, v| with(&drawn, &mesh, t, v));
            let same = |a: &(alloc::vec::Vec<u32>, alloc::vec::Vec<f32>), b: &(alloc::vec::Vec<u32>, alloc::vec::Vec<f32>)| a.0 == b.0 && a.1.iter().zip(&b.1).all(|(x, y)| x.to_bits() == y.to_bits());
            if quick.dot.has_made() {
                // The processor's own code against the instructions worked out: a run of
                // dots at a time, and a dot at a time.
                let made = Drawn::new(&quick, &given, &[]).ok_or("the lit shader wants another count of numbers")?;
                if !same(&runs, &draw(&|t, v| with(&made, &mesh, t, v))) {
                    return Err(format!("picture {}: the processor's own code gives another picture than the instructions worked out, a run of dots at a time", pictures + 1));
                }
                g3d::use_runs(false);
                let singly = draw(&|t, v| with(&made, &mesh, t, v));
                g3d::use_runs(true);
                if !same(&bravo, &singly) {
                    return Err(format!("picture {}: the processor's own code gives another picture than the instructions worked out, a dot at a time", pictures + 1));
                }
            }
            if !same(&rust, &bravo) {
                return Err(format!("picture {}: {} dots differ from the Rust shader's", pictures + 1, rust.0.iter().zip(&bravo.0).filter(|(a, b)| a != b).count()));
            }
            // (A run at a time, the dots are placed along the row by another sum than the Rust
            // shader's are: a colour part may differ by one in a few of them, and no more.)
            let far = rust.0.iter().zip(&runs.0).filter(|(a, b)| (0..4).any(|c| ((**a >> (8 * c)) & 255).abs_diff((**b >> (8 * c)) & 255) > 1)).count();
            if far != 0 || rust.1.iter().zip(&runs.1).any(|(x, y)| x.to_bits() != y.to_bits()) {
                return Err(format!("picture {}: a run of dots at a time, {} dots are further than one from the Rust shader's", pictures + 1, far));
            }
            pictures += 1;
            dots += bravo.0.iter().filter(|c| **c & 0xFF_FFFF != 0).count();
            sum_in(&mut sum, &bravo.0);
        }
    }
    // The dot's stage by itself, on dots that are the same on every computer.
    let mut given = vec![0.0f32; shader.given_len];
    for (k, g) in given.iter_mut().enumerate() {
        *g = ((k * 37 % 19) as f32 - 9.0) / 7.0;
    }
    let drawn = Drawn::new(&program, &given, &[]).ok_or("the lit shader wants another count of numbers")?;
    let mut alone = 0xcbf2_9ce4_8422_2325u64;
    let mut tiny = 0;
    for k in 0..4000u32 {
        let mut var = [[0.0f32; 4]; g3d::MAX_VARYINGS];
        for (j, v) in var.iter_mut().flatten().enumerate() {
            *v = ((k.wrapping_mul(2654435761).wrapping_add(j as u32 * 40503) >> 8) % 2001) as f32 / 1000.0 - 1.0;
        }
        let c = drawn.fragment(&var, k % 3 != 0).unwrap_or([0.0; 4]);
        sum_in(&mut alone, &[c[0].to_bits(), c[1].to_bits(), c[2].to_bits(), c[3].to_bits()]);
        tiny += c.iter().filter(|v| **v != 0.0 && v.abs() < f32::MIN_POSITIVE).count();
    }
    let ((c_once, c_each), (d_once, d_each)) = (program.corner.len(), program.dot.len());
    let coded = if bytes > 0 { format!(" and the same again by {} bytes of the processor's own code, made by the code maker written in Bravo", bytes) } else { String::new() };
    Ok(format!("{} pictures, {} dots, each the Rust shader's bit for bit{coded}; {} + {} instructions a corner, {} + {} a dot; sums {:016x} and {:016x} ({} of the second's numbers too small to be normal: where the processor takes those as nought, as Theos's kernel has a PC's, the second sum is another)", pictures, dots, c_once, c_each, d_once, d_each, sum, alone, tiny))
}

