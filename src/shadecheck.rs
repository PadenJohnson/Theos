//! A shader written in Bravo held to the Rust it stands for, inside Theos: for the Terminal's
//! `selftest`. (The kernel had it as a boot option, `selftest=shade`, until it had no compiler
//! in Rust to make a shader with.)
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
pub fn maker() -> Option<bravo::code::Code> {
    #[cfg(target_arch = "aarch64")]
    {
        bravo::compile(include_str!("g3d/makers/arm64.bravo")).ok()
    }
    #[cfg(target_arch = "x86_64")]
    {
        bravo::compile(include_str!("g3d/makers/x64.bravo")).ok()
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        None
    }
}

/// The processor's own code for a stage, made by the code maker and put where it can be
/// run; the stage uses it from then on. How many bytes of it there are (none: the maker
/// makes none for these instructions).
pub fn code_for(maker: &bravo::code::Code, stage: &mut g3d::shade::Stage, room: &mut dyn FnMut(&[u8]) -> Option<usize>) -> Result<Option<usize>, String> {
    let (placed, places) = stage.placed();
    let args = vec![Value::List(Counted::new(Items(placed.iter().map(|n| Value::Whole(*n)).collect()))), Value::Whole(places as i64)];
    let code = match bravo::run::call(maker, "made", args, &mut Nobody, Limits::default()) {
        Ok(Value::Bytes(code)) => code.0.clone(),
        Ok(_) => return Err(String::from("the code maker gave something that isn't bytes")),
        Err(stopped) => return Err(format!("the code maker stopped at line {}: {}", stopped.line, stopped.message)),
    };
    if code.is_empty() {
        return Ok(None);
    }
    let at = room(&code).ok_or("there was nowhere to put the processor's own code")?;
    // SAFETY: what these checks are for: the code is held to the working out.
    unsafe { stage.set_made(core::mem::transmute::<usize, g3d::shade::Made>(at)) };
    Ok(Some(code.len()))
}

/// A shader's words made up: a corner's stage that hands on what it's brought, and a dot's
/// stage of `long` instructions chosen by `roll`, each working from numbers made before
/// it, of the kinds it needs: what `Program::read` lets through, and nothing this
/// processor's code maker has no instruction for (`rounding`: rounding down and up too,
/// which the ARM one has).
pub fn made_up(roll: &mut dyn FnMut() -> u64, long: usize, pictures: bool, rounding: bool) -> alloc::vec::Vec<u32> {
    use g3d::shade::{op, MAGIC, VERSION};
    let (given, carried) = (1 + roll() as usize % 6, 1 + roll() as usize % 8);
    // The corner's: four numbers for the place, and each carried number from what's brought.
    let mut corner: alloc::vec::Vec<[u32; 5]> = alloc::vec::Vec::new();
    for k in 0..8u32 {
        corner.push([op::IN, k, k, 0, 0]);
    }
    for k in 0..4 + carried as u32 {
        corner.push([op::OUT, 0, k, k % 8, 0]);
    }
    // The dot's.
    let mut dot: alloc::vec::Vec<[u32; 5]> = alloc::vec::Vec::new();
    let (mut numbers, mut truths): (alloc::vec::Vec<u32>, alloc::vec::Vec<u32>) = (alloc::vec::Vec::new(), alloc::vec::Vec::new());
    let mut made = 0u32;
    for k in 0..carried as u32 {
        dot.push([op::IN, made, k, 0, 0]);
        numbers.push(made);
        made += 1;
    }
    for k in 0..given as u32 {
        dot.push([op::GIVEN, made, k, 0, 0]);
        numbers.push(made);
        made += 1;
    }
    for v in [0.0f32, -0.0, 1.0, 0.5, -2.5, 1e-30, 3e38, f32::INFINITY, f32::NAN, 1e-42] {
        if roll() % 3 == 0 {
            dot.push([op::CONST, made, v.to_bits(), 0, 0]);
            numbers.push(made);
            made += 1;
        }
    }
    dot.push([op::FRONT, made, 0, 0, 0]);
    truths.push(made);
    made += 1;
    for _ in 0..long {
        let mut any = |of: &alloc::vec::Vec<u32>| of[(roll() % of.len() as u64) as usize];
        let (a, b, c) = (any(&numbers), any(&numbers), any(&numbers));
        let (s, t, u) = (any(&truths), any(&truths), any(&truths));
        let (code, x, y, z, truth, wide) = match roll() % 24 {
            0 => (op::ADD, a, b, 0, false, 1),
            1 => (op::SUB, a, b, 0, false, 1),
            2 | 3 => (op::MUL, a, b, 0, false, 1),
            4 => (op::DIV, a, b, 0, false, 1),
            5 => (op::MIN, a, b, 0, false, 1),
            6 => (op::MAX, a, b, 0, false, 1),
            7 => (op::NEG, a, 0, 0, false, 1),
            8 => (op::ABS, a, 0, 0, false, 1),
            9 => (op::SQRT, a, 0, 0, false, 1),
            10 | 11 => (op::CHOOSE, s, a, b, false, 1),
            12 => (op::LT, a, b, 0, true, 1),
            13 => (op::LE, a, b, 0, true, 1),
            14 => (op::EQ, a, b, 0, true, 1),
            15 => (op::NE, a, b, 0, true, 1),
            16 => (op::AND, s, t, 0, true, 1),
            17 => (op::OR, s, t, 0, true, 1),
            18 => (op::NOT, s, 0, 0, true, 1),
            19 => (op::CHOOSE, s, t, u, true, 1),
            20 if pictures => (op::PICTURE, 0, a, c, false, 4),
            21 if rounding => (op::FLOOR, a, 0, 0, false, 1),
            22 if rounding => (op::CEIL, a, 0, 0, false, 1),
            _ => (op::ADD, a, c, 0, false, 1),
        };
        dot.push([code, made, x, y, z]);
        for k in 0..wide {
            if truth {
                truths.push(made + k)
            } else {
                numbers.push(made + k)
            }
        }
        made += wide;
    }
    for k in 0..4u32 {
        // (The later numbers oftener: what's worked out last is what's most worth looking at.)
        let from = numbers[numbers.len() - 1 - (roll() % numbers.len().min(6) as u64) as usize];
        dot.push([op::OUT, 0, k, from, 0]);
    }
    if roll() % 2 == 0 {
        dot.push([op::OUT, 0, 4, truths[truths.len() - 1 - (roll() % truths.len().min(4) as u64) as usize], 0]);
    }
    let mut words = vec![MAGIC, VERSION, given as u32, pictures as u32, 8, carried as u32, 8, corner.len() as u32, made, dot.len() as u32];
    for i in corner.iter().chain(dot.iter()) {
        words.extend_from_slice(i);
    }
    words
}

/// Made-up shaders, of every instruction the code makers have code for, on numbers of
/// every sort (noughts of both signs, the very small and the very big, infinity, what
/// isn't a number), a run of 1 to 64 dots and a dot by itself: each answer of each dot has
/// to be the same bits by the instructions worked out and by the processor's own code.
/// How many were tried and how many got code of the processor's own; or the first that
/// differed.
pub fn made_up_both(maker: &bravo::code::Code, room: &mut dyn FnMut(&[u8]) -> Option<usize>, rounds: usize) -> Result<(usize, usize), String> {
    use g3d::shade::{CARRIED_MOST, RUN};
    let mut dice = 0x9E37_79B9_7F4A_7C15u64;
    let mut roll = || {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        dice
    };
    let squares = g3d::Texture::new(8, 8, (0..64u32).map(|k| 0xFF00_0000 | k.wrapping_mul(0x00C5_3A71) & 0xFF_FFFF).collect());
    let sampler = g3d::Sampler::new(g3d::Filter::Linear, g3d::Address::Repeat);
    let specials = [0.0f32, -0.0, 1.0, -1.0, 0.25, 3.5, -7.75, 1e-30, -1e-30, 1e-42, 3e38, -3e38, f32::INFINITY, f32::NEG_INFINITY, f32::NAN, 123456.78];
    let (mut tried, mut coded) = (0, 0);
    for round in 0..rounds {
        let pictured = round % 5 == 0;
        let long = 4 + (roll() % 60) as usize;
        let words = made_up(&mut roll, long, pictured, cfg!(target_arch = "aarch64"));
        let (plain, mut quick) = match (Program::read(&words), Program::read(&words)) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(why), _) | (_, Err(why)) => return Err(format!("round {}: made-up words were turned down: {}", round, why)),
        };
        tried += 1;
        if code_for(maker, &mut quick.dot, room)?.is_none() {
            continue;
        }
        coded += 1;
        let given: alloc::vec::Vec<f32> = (0..plain.given).map(|_| if roll() % 4 == 0 { specials[(roll() % specials.len() as u64) as usize] } else { (roll() % 2001) as f32 / 250.0 - 4.0 }).collect();
        let (mut ones_a, mut ones_b) = (vec![0.0f32; plain.dot.ones()], vec![0.0f32; quick.dot.ones()]);
        plain.dot.ones_for(&given, &mut ones_a);
        quick.dot.ones_for(&given, &mut ones_b);
        let n = 1 + (roll() % 64) as usize;
        let mut inputs = [[0.0f32; RUN]; CARRIED_MOST];
        for row in inputs.iter_mut().take(plain.carried) {
            for v in row.iter_mut().take(n) {
                *v = if roll() % 4 == 0 { specials[(roll() % specials.len() as u64) as usize] } else { (roll() % 4001) as f32 / 500.0 - 4.0 };
            }
        }
        let front = roll() % 2 == 0;
        let pictures = [(&squares, sampler)];
        let pictures: &[(&g3d::Texture, g3d::Sampler)] = if pictured { &pictures } else { &[] };
        let (mut a, mut b) = ([[7.0f32; RUN]; 5], [[7.0f32; RUN]; 5]);
        plain.dot.work(n, &inputs, &ones_a, front, pictures, &mut a);
        quick.dot.work(n, &inputs, &ones_b, front, pictures, &mut b);
        if let Some((row, k)) = (0..5).flat_map(|row| (0..n).map(move |k| (row, k))).find(|(row, k)| a[*row][*k].to_bits() != b[*row][*k].to_bits()) {
            return Err(format!("made-up shader {} ({} instructions, {} dots): answer {} of dot {} is {:?} worked out and {:?} by the processor's own code", round, long, n, row, k, a[row][k], b[row][k]));
        }
        // (And the first dot by itself, the other way each has of working one out.)
        let mut ins = [0.0f32; CARRIED_MOST];
        for (to, row) in ins.iter_mut().zip(&inputs) {
            *to = row[0];
        }
        let (mut one_a, mut one_b) = ([7.0f32; 5], [7.0f32; 5]);
        plain.dot.work_one(&ins, &ones_a, front, pictures, &mut one_a);
        quick.dot.work_one(&ins, &ones_b, front, pictures, &mut one_b);
        if let Some(row) = (0..5).find(|row| one_a[*row].to_bits() != one_b[*row].to_bits() || one_a[*row].to_bits() != a[*row][0].to_bits()) {
            return Err(format!("made-up shader {} ({} instructions): answer {} of a dot by itself is {:?} worked out and {:?} by the processor's own code ({:?} in a run)", round, long, row, one_a[row], one_b[row], a[row][0]));
        }
    }
    Ok((tried, coded))
}

/// `room`: where machine code can be put to be run (what it's handed, and where it then
/// is), if anywhere. `turns`: how many ways each of the three solids is turned (1 to 3:
/// an app does this in one go of its own, which mustn't be long on a slow computer).
/// `rounds`: how many made-up shaders are worked out both ways, where there's code of the
/// processor's own. `clock`: the time in microseconds, where what each way of drawing takes
/// is to be said too (a cube and a ball, the quickest of three goes each: what a real
/// computer's log is wanted for, since a PC's times can't be had from an emulated one).
pub fn check(mut room: Option<&mut dyn FnMut(&[u8]) -> Option<usize>>, turns: usize, rounds: usize, clock: Option<&dyn Fn() -> u64>) -> Result<String, String> {
    let (shader, _) = bravo::shader(LIT, "lit", &mut |file| if file == "space" { Ok(String::from(SPACE)) } else { Err(String::from("there's no such file here")) }).map_err(|problems| format!("{}", problems[0]))?;
    let program = Program::read(&shader.words).map_err(String::from)?;
    // The same shader with code of the processor's own, where there's somewhere to put
    // some and a code maker for this processor (`g3d/makers`, written in Bravo).
    let mut quick = Program::read(&shader.words).map_err(String::from)?;
    let (mut bytes, mut made_up_said) = (0, String::new());
    if let (Some(room), Some(maker)) = (room.as_mut(), maker()) {
        for stage in [&mut quick.corner, &mut quick.dot] {
            bytes += code_for(&maker, stage, &mut **room)?.ok_or("the code maker made nothing for the lit shader")?;
        }
        let (tried, coded) = made_up_both(&maker, &mut **room, rounds)?;
        made_up_said = format!("; {} made-up shaders ({} with code of the processor's own), every answer the same bits both ways", tried, coded);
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
    // How long each way takes, where there's a clock: the quickest of three goes.
    let mut timed = String::new();
    if let Some(clock) = clock {
        let (w, h) = (320usize, 200usize);
        for (name, mesh) in [("a cube", Mesh::cube()), ("a ball of 2304 triangles", Mesh::sphere(24, 48))] {
            let (mid, radius) = mesh.bounds();
            let model = Mat4::rotate_y(0.7).mul(&Mat4::rotate_x(0.42)).mul(&Mat4::scale([1.0 / radius; 3])).mul(&Mat4::translate([-mid[0], -mid[1], -mid[2]]));
            let eye = [0.0, 0.0, 3.2];
            let mvp = Mat4::perspective(0.7, w as f32 / h as f32, 0.5, 20.0).mul(&Mat4::look_at(eye, [0.0; 3], [0.0, 1.0, 0.0])).mul(&model);
            let lit = Lit { mvp, model, normals: model, light: g3d::math::normalize([0.4, 0.7, 0.6]), eye, colour: [0.9, 0.55, 0.2], texture: None, ambient: 0.25, shine: 0.5 };
            let mut given = vec![0.0f32; shader.given_len];
            for (what, numbers) in [("to_screen", lit.mvp.0.concat()), ("to_world", lit.model.0.concat()), ("facings", lit.normals.0.concat()), ("light", lit.light.to_vec()), ("eye", lit.eye.to_vec()), ("colour", lit.colour.to_vec()), ("ambient", vec![lit.ambient]), ("shine", vec![lit.shine]), ("pictured", vec![0.0])] {
                let at = shader.given_at(what).filter(|at| at.len() == numbers.len()).ok_or_else(|| format!("the lit shader has no `{}` of {} numbers", what, numbers.len()))?;
                given[at].copy_from_slice(&numbers);
            }
            let (plain, made) = (Drawn::new(&program, &given, &[]).ok_or("another count of numbers")?, Drawn::new(&quick, &given, &[]).ok_or("another count of numbers")?);
            fn took<S: Shader<Vertex = g3d::mesh::Vertex>>(s: &S, mesh: &Mesh, w: usize, h: usize, clock: &dyn Fn() -> u64) -> u64 {
                let mut best = u64::MAX;
                for _ in 0..3 {
                    let (mut colour, mut depth) = (vec![0xFF00_0000u32; w * h], vec![1.0f32; w * h]);
                    let mut target = Target::new(w, h, &mut colour, Some(&mut depth));
                    let all = Viewport::whole(&target);
                    let from = clock();
                    g3d::draw(&mut target, &all, &Pipeline::SOLID, s, &mesh.vertices, Some(&mesh.indices));
                    best = best.min(clock().saturating_sub(from));
                }
                best
            }
            let ms = |us: u64| format!("{}.{} ms", us / 1000, us % 1000 / 100);
            let (rust, worked) = (took(&lit, &mesh, w, h, clock), took(&plain, &mesh, w, h, clock));
            let by_code = if quick.dot.has_made() { format!(", {} by the processor's own code", ms(took(&made, &mesh, w, h, clock))) } else { String::new() };
            timed.push_str(&format!("; {} at {} by {}: {} by the Rust shader, {} by the instructions worked out{}", name, w, h, ms(rust), ms(worked), by_code));
        }
    }
    let coded = if bytes > 0 { format!(" and the same again by {} bytes of the processor's own code, made by the code maker written in Bravo", bytes) } else { String::new() };
    Ok(format!("{} pictures, {} dots, each the Rust shader's bit for bit{coded}{made_up_said}{timed}; {} + {} instructions a corner, {} + {} a dot; sums {:016x} and {:016x} ({} of the second's numbers too small to be normal: where the processor takes those as nought, as Theos's kernel has a PC's, the second sum is another)", pictures, dots, c_once, c_each, d_once, d_each, sum, alone, tiny))
}

