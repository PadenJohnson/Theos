//! Shaders written in Bravo (`src/g3d/shaders/*.bravo`), made into instructions
//! (`src/bravo/shade.rs`) and worked out by the processor (`src/g3d/shade.rs`), held to the
//! shaders written in Rust they stand for: the same picture, every bit of every dot.

use std::time::Instant;

use super::g3d::math::Mat4;
use super::g3d::mesh::Mesh;
use super::g3d::shade::{Drawn, Program};
use super::g3d::{self, Address, Cull, Filter, Lit, Pipeline, Run, Sampler, Shader, Texture, Varyings, V4};
use super::{check, Frame};

pub const SPACE: &str = include_str!("../../../src/g3d/shaders/space.bravo");
pub const LIT: &str = include_str!("../../../src/g3d/shaders/lit.bravo");
/// Memory that machine code can be run from, as `bravotest` has it.
#[path = "../../bravotest/src/runnable.rs"]
mod runnable;

/// The processor's own code for a stage, made by the code maker written in Bravo for this
/// kind of processor and put where it can be run (`shadecheck::code_for`, as Theos itself
/// does it); how many bytes (none: the maker makes none for these instructions, or
/// there's no maker for this processor).
fn give_code(maker: Option<&super::bravo::code::Code>, stage: &mut super::g3d::shade::Stage) -> Option<usize> {
    match super::shadecheck::code_for(maker?, stage, &mut |bytes| runnable::runnable(bytes)) {
        Ok(bytes) => bytes,
        Err(why) => panic!("{}", why),
    }
}

/// A shader's text made ready, with Bravo's space library where it asks for it.
pub fn made(source: &str, name: &str) -> Result<(super::bravo::shade::Shader, Program), String> {
    let (shader, _) = super::bravo::shader(source, name, &mut |file| if file == "space" { Ok(String::from(SPACE)) } else { Err(format!("there's no `{}` here", file)) }).map_err(|problems| problems.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("; "))?;
    let program = Program::read(&shader.words).map_err(String::from)?;
    Ok((shader, program))
}

/// The same shader coloured a dot at a time, for holding its runs to.
struct ADotAtATime<'a>(&'a Drawn<'a>);

impl Shader for ADotAtATime<'_> {
    type Vertex = super::g3d::mesh::Vertex;
    const VARYINGS: usize = g3d::MAX_VARYINGS;
    const RUNS: bool = true;
    fn vertex(&self, v: &Self::Vertex, out: &mut Varyings) -> V4 {
        self.0.vertex(v, out)
    }
    fn fragment(&self, var: &Varyings, front: bool) -> Option<V4> {
        self.0.fragment(var, front)
    }
    fn run(&self, r: &Run, wanted: u64, out: &mut [u32], write_alpha: bool) -> u64 {
        g3d::run_by_fragment(self, r, wanted, out, write_alpha)
    }
}

/// What the lit shader is given, in the order its `Given` has them, by their names.
fn given_for(shader: &super::bravo::shade::Shader, lit: &Lit) -> Vec<f32> {
    let mut given = vec![0.0f32; shader.given_len];
    let mut put = |name: &str, numbers: &[f32]| match shader.given_at(name) {
        Some(at) if at.len() == numbers.len() => given[at].copy_from_slice(numbers),
        _ => panic!("the lit shader has no `{}` of {} numbers", name, numbers.len()),
    };
    put("to_screen", &lit.mvp.0.concat());
    put("to_world", &lit.model.0.concat());
    put("facings", &lit.normals.0.concat());
    put("light", &lit.light);
    put("eye", &lit.eye);
    put("colour", &lit.colour);
    put("ambient", &[lit.ambient]);
    put("shine", &[lit.shine]);
    put("pictured", &[if lit.texture.is_some() { 1.0 } else { 0.0 }]);
    given
}

/// A solid seen from in front, turned a little: what the Rust shader is set to for it.
fn lit_for<'a>(mesh: &Mesh, w: usize, h: usize, angle: f32, texture: Option<(&'a Texture, Sampler)>, shine: f32) -> Lit<'a> {
    let (mid, radius) = mesh.bounds();
    let model = Mat4::rotate_y(angle).mul(&Mat4::rotate_x(angle * 0.6)).mul(&Mat4::scale([1.0 / radius; 3])).mul(&Mat4::translate([-mid[0], -mid[1], -mid[2]]));
    let eye = [0.0, 0.0, 3.2];
    let view = Mat4::look_at(eye, [0.0; 3], [0.0, 1.0, 0.0]);
    let proj = Mat4::perspective(0.7, w as f32 / h as f32, 0.5, 20.0);
    Lit { mvp: proj.mul(&view).mul(&model), model, normals: model, light: g3d::math::normalize([0.4, 0.7, 0.6]), eye, colour: [0.9, 0.55, 0.2], texture, ambient: 0.25, shine }
}

/// A picture to look in: squares of four colours, with their edges between dots.
fn squares() -> Texture {
    let (w, h) = (48usize, 32usize);
    let px = (0..w * h)
        .map(|k| {
            let (x, y) = (k % w, k / w);
            let c: u32 = match ((x / 6) % 2, (y / 4) % 2) {
                (0, 0) => 0xE8_30_30,
                (1, 0) => 0x30_C8_40,
                (0, 1) => 0x30_50_E0,
                _ => 0xF0_E8_A0,
            };
            0xFF00_0000 | c.wrapping_add((x * 3 + y * 5) as u32 & 0x0F)
        })
        .collect();
    Texture::new(w, h, px)
}

/// How many dots two pictures differ in, and the most any colour part differs by.
fn differ(a: &Frame, b: &Frame) -> (usize, u32) {
    let mut most = 0;
    let n = a
        .color
        .iter()
        .zip(&b.color)
        .filter(|(x, y)| {
            if x == y {
                return false;
            }
            for shift in [0, 8, 16, 24] {
                most = most.max(((**x >> shift) & 255).abs_diff((**y >> shift) & 255));
            }
            true
        })
        .count();
    (n, most)
}

fn same_depths(a: &Frame, b: &Frame) -> bool {
    a.depth.iter().zip(&b.depth).all(|(x, y)| x.to_bits() == y.to_bits())
}

pub fn shaders(bench: bool) {
    let (shader, program) = match made(LIT, "lit") {
        Ok(made) => made,
        Err(why) => {
            check("the lit shader written in Bravo is made into instructions", false, why);
            return;
        }
    };
    check("the lit shader written in Bravo is made into instructions", true, ());
    check(
        "it's given 60 numbers, a corner brings 8, 8 are carried, and it looks in one picture",
        (shader.given_len, shader.brings_len, shader.carried, shader.pictures) == (60, 8, 8, 1),
        (shader.given_len, shader.brings_len, shader.carried, shader.pictures),
    );
    let ((corner_once, corner_each), (dot_once, dot_each)) = (program.corner.len(), program.dot.len());
    println!(
        "      (the corner's stage: {} instructions once a drawing and {} for each corner, {} numbers held at once; the dot's: {} once a drawing and {} for each dot, {} held at once; {} words in all)",
        corner_once,
        corner_each,
        program.corner.places(),
        dot_once,
        dot_each,
        program.dot.places(),
        shader.words.len()
    );
    check("no dot of it is ever left out", !program.leaves_out, ());

    // The same picture as the Rust shader's, bit for bit: every dot's colour and depth.
    let (w, h) = (320, 200);
    let texture = squares();
    let sampler = Sampler::new(Filter::Linear, Address::Repeat);
    let open = Pipeline { cull: Cull::None, ..Pipeline::SOLID };
    let solids = [("a cube", Mesh::cube()), ("a ball", Mesh::sphere(24, 48)), ("a ring", Mesh::torus(0.7, 0.3, 48, 24))];
    let ways: [(&str, bool, f32, &Pipeline); 4] = [("plain", false, 0.5, &Pipeline::SOLID), ("without a highlight", false, 0.0, &Pipeline::SOLID), ("with a picture on it", true, 0.5, &Pipeline::SOLID), ("its back faces drawn too", true, 0.5, &open)];
    let (mut dots, mut wrong, mut wrong_runs, mut near, mut near_most) = (0usize, 0usize, 0usize, 0usize, 0u32);
    for (name, mesh) in &solids {
        for (how, pictured, shine, pipe) in ways {
            for angle in [0.3f32, 1.1, 2.6] {
                let lit = lit_for(mesh, w, h, angle, pictured.then_some((&texture, sampler)), shine);
                let given = given_for(&shader, &lit);
                let pictures = [(&texture, sampler)];
                let Some(drawn) = Drawn::new(&program, &given, if pictured { &pictures } else { &[] }) else {
                    check("the lit shader is handed as many numbers as it wants", false, given.len());
                    return;
                };
                // A dot at a time, both: the same sums on the same numbers.
                g3d::use_runs(false);
                let (mut rust, mut bravo) = (Frame::new(w, h), Frame::new(w, h));
                rust.draw(pipe, &lit, &mesh.vertices, Some(&mesh.indices));
                bravo.draw(pipe, &drawn, &mesh.vertices, Some(&mesh.indices));
                let (n, _) = differ(&rust, &bravo);
                if n != 0 || !same_depths(&rust, &bravo) {
                    wrong += 1;
                    println!("      ({} {}, turned {}: {} dots differ)", name, how, angle, n);
                }
                dots += rust.lit();
                // A run at a time: the same as its own dots one at a time, and next to the
                // Rust shader's (whose dots are placed along a row by a sum of another shape).
                g3d::use_runs(true);
                let (mut runs, mut singly) = (Frame::new(w, h), Frame::new(w, h));
                runs.draw(pipe, &drawn, &mesh.vertices, Some(&mesh.indices));
                singly.draw(pipe, &ADotAtATime(&drawn), &mesh.vertices, Some(&mesh.indices));
                if differ(&runs, &singly).0 != 0 || !same_depths(&runs, &singly) {
                    wrong_runs += 1;
                }
                let (n, most) = differ(&runs, &rust);
                near += n;
                near_most = near_most.max(most);
            }
        }
    }
    check(&format!("the lit shader in Bravo gives the Rust shader's picture bit for bit ({} pictures of three solids, plain, without a highlight, with a picture, back faces too; {} dots)", solids.len() * ways.len() * 3, dots), wrong == 0, wrong);
    check("a run of dots at a time gives what a dot at a time gives, bit for bit", wrong_runs == 0, wrong_runs);
    check(&format!("and next to the Rust shader's picture, {} of those dots differ, by {} of 255 at the most (a run's dots are placed along the row by another sum)", near, near_most), near_most <= 1 && near * 200 < dots.max(1), (near, near_most));

    // What a shader can't have is said, in words about shaders.
    let cant = |what: &str, source: &str, says: &str| {
        let got = made(source, "wrong").err().unwrap_or_default();
        check(&format!("a shader {} is told so", what), got.contains(says), got);
    };
    let around = |corner: &str, colour: &str| format!("use \"space\"\n\nrecord Corner\n    place: Point\nend\n\nrecord Carried\n    place: Point\nend\n\nrecord Placed\n    at: Screen\n    carried: Carried\nend\n\nfunction corner(c: Corner) returns Placed\n{}end\n\nfunction colour(carried: Carried) returns Dot\n{}end\n", corner, colour);
    let plain_corner = "    return Placed(at: placed_plain(c.place), carried: Carried(place: c.place))\n";
    let helper = "\nfunction placed_plain(p: Point) returns Screen\n    return Screen(x: p.x, y: p.y, z: p.z, w: 1.0)\nend\n";
    let with = |colour: &str| format!("{}{}", around(plain_corner, colour), helper);
    cant("with a `while`", &with("    var n = 0.0\n    while n < carried.place.x\n        n = n + 1.0\n    end\n    return Dot(red: n, green: 0.0, blue: 0.0, solid: 1.0)\n"), "can't have `while`");
    cant("with a list", &with("    let all = [carried.place.x, 2.0]\n    return Dot(red: all[1], green: 0.0, blue: 0.0, solid: 1.0)\n"), "no lists");
    cant("that shows something", &with("    show carried.place.x\n    return Dot(red: 0.0, green: 0.0, blue: 0.0, solid: 1.0)\n"), "can't `show`");
    cant("with a whole number that depends on a dot", &with("    var steps = 1\n    if carried.place.x > 0.0 then\n        steps = 2\n    end\n    var n = 0.0\n    repeat steps times\n        n = n + 0.25\n    end\n    return Dot(red: n, green: 0.0, blue: 0.0, solid: 1.0)\n"), "known when it's made");
    cant("whose function calls itself", &format!("{}\nfunction again(n: number) returns number\n    if n > 8.0 then\n        return n\n    end\n    return again(n * 2.0)\nend\n", with("    return Dot(red: again(carried.place.x), green: 0.0, blue: 0.0, solid: 1.0)\n")), "comes to call itself");
    cant("with a loop of too many rounds", &with("    var n = 0.0\n    repeat 100000 times\n        n = n + carried.place.x\n    end\n    return Dot(red: n, green: 0.0, blue: 0.0, solid: 1.0)\n"), "rounds");
    cant("with no `colour`", "use \"space\"\n\nrecord Corner\n    place: Point\nend\n\nfunction corner(c: Corner) returns Point\n    return c.place\nend\n", "two functions");
    cant("whose `corner` gives the wrong thing", &around("    return Placed(at: Screen(x: 0.0, y: 0.0, z: 0.0, w: 1.0), carried: Carried(place: c.place))\n", "    return Dot(red: 0.0, green: 0.0, blue: 0.0, solid: 1.0)\n").replace("function corner(c: Corner) returns Placed\n    return Placed(at: Screen(x: 0.0, y: 0.0, z: 0.0, w: 1.0), carried: Carried(place: c.place))\n", "function corner(c: Corner) returns Carried\n    return Carried(place: c.place)\n"), "gives back a record of two things");

    // A dot left out, a loop written out, a `let` outside the functions: what the words do.
    let holes = with("    if carried.place.x * carried.place.x + carried.place.y * carried.place.y < 0.25 then\n        return nothing\n    end\n    var n = 0.0\n    for k from 1 to 3\n        n = n + carried.place.z * part\n    end\n    return Dot(red: n, green: carried.place.y, blue: 0.5, solid: 1.0)\n")
        .replace("function colour(carried: Carried) returns Dot", "let part = 0.5\n\nfunction colour(carried: Carried) returns maybe Dot");
    match made(&holes, "holes") {
        Err(why) => check("a shader that leaves dots out, with a loop and a `let` of its own, is made", false, why),
        Ok((_, program)) => {
            check("a shader that leaves dots out, with a loop and a `let` of its own, is made", program.leaves_out, ());
            let drawn = Drawn::new(&program, &[], &[]).expect("it's given nothing");
            let mut var: Varyings = [[0.0; 4]; g3d::MAX_VARYINGS];
            var[0] = [0.1, 0.2, 0.8, 0.0];
            check("a dot inside the hole isn't drawn", drawn.fragment(&var, true).is_none(), ());
            var[0] = [0.6, 0.25, 0.8, 0.0];
            let got = drawn.fragment(&var, true);
            // (0.8 * 0.5 three times over, summed in 32 bits as the instructions do.)
            let n = 0.0f32 + 0.8f32 * 0.5 + 0.8f32 * 0.5 + 0.8f32 * 0.5;
            check("a dot outside it gets what the loop summed", got == Some([n, 0.25, 0.5, 1.0]), got);
        }
    }

    // Words that were damaged are turned down, or do no harm: nothing reaches past its places.
    let mut dice = 0x9E37_79B9_7F4A_7C15u64;
    let mut roll = || {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        dice
    };
    let (mut turned_down, mut ran) = (0, 0);
    for _ in 0..20_000 {
        let mut words = shader.words.clone();
        for _ in 0..1 + roll() % 3 {
            let at = (roll() % words.len() as u64) as usize;
            words[at] = match roll() % 4 {
                0 => roll() as u32,
                1 => words[at] ^ (1 << (roll() % 32)),
                2 => (roll() % 70) as u32,
                _ => words[(roll() % words.len() as u64) as usize],
            };
        }
        match Program::read(&words) {
            Err(_) => turned_down += 1,
            Ok(program) => {
                ran += 1;
                let given = vec![0.5f32; program.given];
                if let Some(drawn) = Drawn::new(&program, &given, &[]) {
                    let mut var: Varyings = [[0.25; 4]; g3d::MAX_VARYINGS];
                    let v = super::g3d::mesh::Vertex { pos: [0.1, 0.2, 0.3], normal: [0.0, 1.0, 0.0], uv: [0.5, 0.5] };
                    std::hint::black_box(drawn.vertex(&v, &mut var));
                    std::hint::black_box(drawn.fragment(&var, true));
                    // (And a run of them, which is worked out another way.)
                    let step: Varyings = [[0.01; 4]; g3d::MAX_VARYINGS];
                    let run = Run { var, dx: &step, dy: &step, iw: 1.0, iw_dx: 0.001, iw_dy: 0.0, front: roll() & 1 == 0 };
                    let mut out = [0u32; 64];
                    let wide = 1 + (roll() % 64) as usize;
                    std::hint::black_box(drawn.run(&run, u64::MAX, &mut out[..wide], false));
                }
            }
        }
    }
    check(&format!("20000 damaged shaders: {} turned down, {} worked out without harm", turned_down, ran), turned_down + ran == 20_000 && turned_down > 0, (turned_down, ran));

    // The processor's own code, made from the instructions by a code maker written in Bravo
    // (`src/g3d/makers`): held to the working out it stands for, bit for bit.
    let maker = super::shadecheck::maker();
    let mut quick = Program::read(&shader.words).expect("the same words as before");
    let coded = (give_code(maker.as_ref(), &mut quick.corner), give_code(maker.as_ref(), &mut quick.dot));
    if maker.is_some() {
        check("the code maker written in Bravo makes this processor's own code for the lit shader's two stages", coded.0.is_some() && coded.1.is_some(), coded);
        println!("      ({} bytes of it for a corner's {} instructions, {} for a dot's {})", coded.0.unwrap_or(0), program.corner.len().1, coded.1.unwrap_or(0), program.dot.len().1);
        let (mut wrong, mut wrong_singly, mut pictures_drawn) = (0, 0, 0);
        for (_, mesh) in &solids {
            for (_, pictured, shine, pipe) in ways {
                for angle in [0.3f32, 1.1, 2.6] {
                    let lit = lit_for(mesh, w, h, angle, pictured.then_some((&texture, sampler)), shine);
                    let given = given_for(&shader, &lit);
                    let pictures = [(&texture, sampler)];
                    let pictures: &[(&Texture, Sampler)] = if pictured { &pictures } else { &[] };
                    let (plain, made) = (Drawn::new(&program, &given, pictures).expect("as many numbers"), Drawn::new(&quick, &given, pictures).expect("as many numbers"));
                    for runs in [true, false] {
                        g3d::use_runs(runs);
                        let (mut a, mut b) = (Frame::new(w, h), Frame::new(w, h));
                        a.draw(pipe, &plain, &mesh.vertices, Some(&mesh.indices));
                        b.draw(pipe, &made, &mesh.vertices, Some(&mesh.indices));
                        if differ(&a, &b).0 != 0 || !same_depths(&a, &b) {
                            if runs { wrong += 1 } else { wrong_singly += 1 }
                        }
                    }
                    pictures_drawn += 1;
                }
            }
        }
        g3d::use_runs(true);
        check(&format!("the processor's own code gives what the instructions worked out give, bit for bit ({} pictures, a run of dots at a time)", pictures_drawn), wrong == 0, wrong);
        check("and a dot at a time", wrong_singly == 0, wrong_singly);

        // Made-up shaders, of every instruction the makers have code for, on numbers of every
        // sort (noughts of both signs, the very small and the very big, infinity, what
        // isn't a number): each answer of each dot the same bits both ways. (The check is
        // Theos's own, `shadecheck::made_up_both`: the Terminal's `selftest` runs fewer.)
        let both = super::shadecheck::made_up_both(maker.as_ref().expect("there's a maker"), &mut |bytes| runnable::runnable(bytes), 3000);
        check(
            &format!("{} made-up shaders ({} with code of the processor's own) give the same bits both ways, a run of dots and a dot by itself", both.as_ref().map_or(0, |b| b.0), both.as_ref().map_or(0, |b| b.1)),
            matches!(both, Ok((3000, coded)) if coded > 2000),
            both,
        );

        // What the maker has no instruction for is worked out the other way, as before.
        let with_sine = made(&with("    return Dot(red: sin(carried.place.x), green: power(carried.place.y, 2.0), blue: 0.5, solid: 1.0)\n"), "sine").map(|(_, mut p)| give_code(maker.as_ref(), &mut p.dot));
        check("a shader with a sine in it gets no code of the processor's own, and is worked out as before", matches!(with_sine, Ok(None)), with_sine);
    }

    // The dot's stage by itself on 4,000 made-up dots, summed bit by bit, as the Terminal's
    // `selftest` sums it inside Theos (`src/shadecheck.rs`): the sum is the same wherever the working out
    // is. On a PC Theos's kernel has the processor take numbers too small to be normal
    // (below about 1e-38) as nought, where apps there, and everything on ARM, keep them,
    // and the lit shader's highlight (a 32nd power) goes that small: so there are two
    // sums, and here both are worked out, the second with this processor set as the
    // kernel sets a PC's. No dot's colour differs by it.
    let mut given = vec![0.0f32; shader.given_len];
    for (k, g) in given.iter_mut().enumerate() {
        *g = ((k * 37 % 19) as f32 - 9.0) / 7.0;
    }
    let made_up = |program: &Program| {
        let drawn = Drawn::new(program, &given, &[]).expect("as many numbers as it wants");
        let (mut sum, mut tiny) = (0xcbf2_9ce4_8422_2325u64, 0);
        for k in 0..4000u32 {
            let mut var: Varyings = [[0.0f32; 4]; g3d::MAX_VARYINGS];
            for (j, v) in var.iter_mut().flatten().enumerate() {
                *v = ((k.wrapping_mul(2654435761).wrapping_add(j as u32 * 40503) >> 8) % 2001) as f32 / 1000.0 - 1.0;
            }
            let c = drawn.fragment(&var, k % 3 != 0).unwrap_or([0.0; 4]);
            for v in c {
                sum = (sum ^ v.to_bits() as u64).wrapping_mul(0x100_0000_01b3);
                tiny += (v != 0.0 && v.abs() < f32::MIN_POSITIVE) as usize;
            }
        }
        (sum, tiny)
    };
    let (kept, tiny) = made_up(&program);
    #[cfg(target_arch = "aarch64")]
    let as_nought = {
        // (FPCR's FZ: numbers too small to be normal are nought, coming in and going out.)
        let before: u64;
        unsafe {
            std::arch::asm!("mrs {0}, fpcr", out(reg) before);
            std::arch::asm!("msr fpcr, {0}", in(reg) before | 1 << 24);
        }
        let got = made_up(&program);
        unsafe { std::arch::asm!("msr fpcr, {0}", in(reg) before) };
        Some(got)
    };
    #[cfg(not(target_arch = "aarch64"))]
    let as_nought: Option<(u64, usize)> = None;
    match as_nought {
        Some((nought, left)) => {
            println!("      (the dot's stage on 4000 made-up dots sums to {:016x} with numbers too small to be normal kept, {} of its {} numbers being that small; to {:016x} with them taken as nought, as Theos's kernel has a PC's processor take them)", kept, tiny, 16000, nought);
            check("with the smallest numbers taken as nought the sum is another, and none of them is left", nought != kept && left == 0 && tiny > 0, (left, tiny));
        }
        None => println!("      (the dot's stage on 4000 made-up dots sums to {:016x}, {} of its numbers too small to be normal)", kept, tiny),
    }

    if bench {
        // How long a picture takes each way, on one core.
        let (w, h) = (960, 600);
        g3d::set_runner(|n, f| (0..n).for_each(f), 1);
        for (solid, what, pictured) in [("a ball of 9,216 triangles", "plain", false), ("a ball of 9,216 triangles", "with a picture", true), ("a cube", "plain", false), ("a cube", "with a picture", true)] {
            let mesh = if solid == "a cube" { Mesh::cube() } else { Mesh::sphere(48, 96) };
            let lit = lit_for(&mesh, w, h, 0.7, pictured.then_some((&texture, sampler)), 0.5);
            let given = given_for(&shader, &lit);
            let pictures = [(&texture, sampler)];
            let drawn = Drawn::new(&program, &given, if pictured { &pictures } else { &[] }).expect("as many numbers as it wants");
            let time = |draw: &dyn Fn(&mut Frame)| {
                let mut best = f64::MAX;
                let mut frame = Frame::new(w, h);
                for _ in 0..7 {
                    frame = Frame::new(w, h);
                    let t = Instant::now();
                    draw(&mut frame);
                    best = best.min(t.elapsed().as_secs_f64() * 1000.0);
                }
                (best, frame.lit())
            };
            g3d::use_runs(true);
            let quickly = Drawn::new(&quick, &given, if pictured { &pictures } else { &[] }).expect("as many numbers as it wants");
            let (made_code, _) = time(&|f| {
                let _ = f.draw(&Pipeline::SOLID, &quickly, &mesh.vertices, Some(&mesh.indices));
            });
            let (rust, dots) = time(&|f| {
                let _ = f.draw(&Pipeline::SOLID, &lit, &mesh.vertices, Some(&mesh.indices));
            });
            let (bravo, _) = time(&|f| {
                let _ = f.draw(&Pipeline::SOLID, &drawn, &mesh.vertices, Some(&mesh.indices));
            });
            g3d::use_runs(false);
            let (bravo_singly, _) = time(&|f| {
                let _ = f.draw(&Pipeline::SOLID, &drawn, &mesh.vertices, Some(&mesh.indices));
            });
            g3d::use_runs(true);
            println!("{} {} at {}x{} ({} dots, {} corners), one core: the Rust shader {:.1} ms; the Bravo shader {:.1} ms a run at a time ({:.1} times), {:.1} ms a dot at a time{}", solid, what, w, h, dots, mesh.vertices.len(), rust, bravo, bravo / rust, bravo_singly, if quick.dot.has_made() { format!("; with the processor's own code {:.1} ms ({:.2} times the Rust shader's)", made_code, made_code / rust) } else { String::new() });
        }
    }
    g3d::use_runs(true);
}
