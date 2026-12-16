//! A world written as words, and read back: a scene.
//!
//! This is what a game studio saves and a game loads: a file of plain text, a line a thing,
//! that a person can read, change by hand and keep under their own name. A world made by a
//! program and a scene laid out in a studio are the same words.
//!
//! ```text
//! scene 1
//! gravity 0 600
//! look 240 150
//! block "ground" 240 290 480 20 fixed colour 808890
//! ball "ball" 100 50 12 colour e0352b bouncy 0.6 speed 30 0
//! ```
//!
//! After a thing's kind, where it is and its size come the things about it that aren't the
//! usual, each by its word, in any order. A word this reader doesn't know stops the reading
//! with the line's number: a scene from a newer Theos isn't half read.
//!
//! A world in space is written the same way with a number more for each place and size,
//! and begins `space 1`: `block "crate" 0 0 20 40 40 40` is where its middle is (across,
//! away, up) and how wide, deep and tall it is.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::space::Space;
use super::{degrees, Camera, Form, Join, Moves, Thing, World};

/// The most a scene's words can be (bytes).
pub const WORDS_MOST: usize = 1024 * 1024;

/// A number as a scene has it: whole where it is whole, otherwise to a thousandth.
fn number(v: f64) -> String {
    let rounded = libm::round(v * 1000.0) / 1000.0;
    if rounded == libm::trunc(rounded) && rounded.abs() < 1.0e15 {
        format!("{}", rounded as i64)
    } else {
        format!("{}", rounded)
    }
}

fn quoted(words: &str) -> String {
    let mut out = String::from("\"");
    for c in words.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A line's words: split at spaces, with what's between quotes one word.
fn words(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c == ' ' || c == '\t' {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut word = String::new();
            loop {
                match chars.next() {
                    Some('"') => break,
                    Some('\\') => match chars.next() {
                        Some('n') => word.push('\n'),
                        Some(c) => word.push(c),
                        None => return Err(String::from("a quote isn't closed")),
                    },
                    Some(c) => word.push(c),
                    None => return Err(String::from("a quote isn't closed")),
                }
            }
            out.push(word);
        } else {
            let mut word = String::new();
            while let Some(&c) = chars.peek() {
                if c == ' ' || c == '\t' {
                    break;
                }
                word.push(c);
                chars.next();
            }
            out.push(word);
        }
    }
    Ok(out)
}

/// What a line says about a thing after its kind, place and size.
enum Said {
    Turned(f64),
    Moves(Moves),
    Upright,
    Ghost,
    Colour(u32),
    Caption(String),
    Picture(String),
    Layer(i32),
    Hidden,
    Bouncy(f64),
    Grip(f64),
    Heavy(f64),
    Spin(f64),
    /// As many numbers as the world has directions.
    Speed(Vec<f64>),
}

/// The words about a thing that aren't the usual (all but its speed).
fn about(t: &Thing, bounce: f64, grip: f64, turned: f64, spin: f64) -> String {
    let mut out = String::new();
    let mut add = |words: String| {
        out.push(' ');
        out.push_str(&words);
    };
    if turned.abs() > 0.0005 {
        add(format!("turned {}", number(turned)));
    }
    match t.moves {
        Moves::Free => {}
        Moves::Fixed => add(String::from("fixed")),
        Moves::Driven => add(String::from("driven")),
    }
    if t.upright {
        add(String::from("upright"));
    }
    if t.ghost {
        add(String::from("ghost"));
    }
    if t.colour != 0x8A8F98 {
        add(format!("colour {:06x}", t.colour & 0xFF_FFFF));
    }
    if !t.caption.is_empty() {
        add(format!("caption {}", quoted(&t.caption)));
    }
    if !t.picture.is_empty() {
        add(format!("picture {}", quoted(&t.picture)));
    }
    if t.layer != 0 {
        add(format!("layer {}", t.layer));
    }
    if t.hidden {
        add(String::from("hidden"));
    }
    if (bounce - 0.1).abs() > 0.0005 {
        add(format!("bouncy {}", number(bounce)));
    }
    if (grip - 0.6).abs() > 0.0005 {
        add(format!("grip {}", number(grip)));
    }
    if (t.heavy - 1.0).abs() > 0.0005 {
        add(format!("heavy {}", number(t.heavy)));
    }
    if spin.abs() > 0.0005 {
        add(format!("spin {}", number(spin)));
    }
    out
}

/// A number among a line's words.
fn num(w: &[String], k: usize) -> Result<f64, String> {
    let word = w.get(k).ok_or_else(|| format!("a number is missing after `{}`", w[k.saturating_sub(1).min(w.len() - 1)]))?;
    word.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("`{}` isn't a number", word))
}

/// What a line's words from `k` on say about its thing (`directions`: 2 in a flat world, 3
/// in space).
fn said(w: &[String], mut k: usize, directions: usize) -> Result<Vec<Said>, String> {
    let mut out = Vec::new();
    while k < w.len() {
        let word = w[k].as_str();
        k += 1;
        let takes = match word {
            "turned" | "colour" | "caption" | "picture" | "layer" | "bouncy" | "grip" | "heavy" | "spin" => 1,
            "speed" => directions,
            _ => 0,
        };
        if k + takes > w.len() {
            return Err(format!("something is missing after `{}`", word));
        }
        out.push(match word {
            "turned" => Said::Turned(num(w, k)?),
            "fixed" => Said::Moves(Moves::Fixed),
            "driven" => Said::Moves(Moves::Driven),
            "upright" => Said::Upright,
            "ghost" => Said::Ghost,
            "colour" => Said::Colour(u32::from_str_radix(&w[k], 16).map_err(|_| format!("`{}` isn't a colour (six letters and digits, as in `e0352b`)", w[k]))? & 0xFF_FFFF),
            "caption" => Said::Caption(w[k].clone()),
            "picture" => Said::Picture(w[k].clone()),
            "layer" => Said::Layer(num(w, k)?.clamp(-1000.0, 1000.0) as i32),
            "hidden" => Said::Hidden,
            "bouncy" => Said::Bouncy(num(w, k)?),
            "grip" => Said::Grip(num(w, k)?),
            "heavy" => Said::Heavy(num(w, k)?),
            "spin" => Said::Spin(num(w, k)?),
            "speed" => Said::Speed((0..directions).map(|d| num(w, k + d)).collect::<Result<Vec<f64>, String>>()?),
            other => return Err(format!("`{}` isn't something this Theos knows about a thing", other)),
        });
        k += takes;
    }
    Ok(out)
}

/// A scene's lines that say something, each as its words with its number; the first must
/// be `first 1`.
fn lines(text: &str, first: &str) -> Result<Vec<(usize, Vec<String>)>, String> {
    if text.len() > WORDS_MOST {
        return Err(String::from("the scene is too big (over 1 MB of words)"));
    }
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("--") {
            continue;
        }
        let w = words(line).map_err(|why| format!("line {} of the scene: {}", n + 1, why))?;
        if out.is_empty() {
            let other = if first == "scene" { "space" } else { "scene" };
            if w[0] == other {
                let (is, wants) = if first == "scene" { ("a world in space", "`use game3d`") } else { ("a flat world", "`use game`") };
                return Err(format!("this scene is {}: a program that says {} reads it", is, wants));
            }
            if w[0] != first || w.get(1).map(String::as_str) != Some("1") {
                return Err(format!("line {} of the scene: a scene's first line is `{} 1`", n + 1, first));
            }
        }
        out.push((n + 1, w));
    }
    if out.is_empty() {
        return Err(format!("there's no scene in these words (a scene's first line is `{} 1`)", first));
    }
    Ok(out)
}

impl World {
    /// The world as a scene's words.
    pub fn to_words(&self) -> String {
        let mut out = String::from("scene 1\n");
        let g = self.gravity_now();
        out.push_str(&format!("gravity {} {}\n", number(g[0]), number(g[1])));
        if let Camera::At(p) = self.camera {
            out.push_str(&format!("look {} {}\n", number(p[0]), number(p[1])));
        }
        for (i, t) in self.things.iter().enumerate() {
            let b = &self.bodies.bodies[i];
            let mut line = match t.form {
                Form::Block { wide, tall } | Form::Solid { wide, tall, .. } => format!("block {} {} {} {} {}", quoted(&t.kind), number(b.pos[0]), number(b.pos[1]), number(wide), number(tall)),
                Form::Ball { radius } => format!("ball {} {} {} {}", quoted(&t.kind), number(b.pos[0]), number(b.pos[1]), number(radius)),
            };
            line.push_str(&about(t, b.bounce, b.grip, degrees(b.angle), degrees(b.spin)));
            if b.vel[0].abs() > 0.0005 || b.vel[1].abs() > 0.0005 {
                line.push_str(&format!(" speed {} {}", number(b.vel[0]), number(b.vel[1])));
            }
            out.push_str(&line);
            out.push('\n');
        }
        // What's joined, each thing by its place among the lines above (the first is 1).
        let place = |id: u32| self.things.iter().position(|t| t.id == id).map_or(0, |i| i + 1);
        for j in self.joined() {
            let line = match (j.join, j.b) {
                (Join::Hinge, Some(b)) => format!("hinge {} {} {} {}", place(j.a), place(b), number(j.from[0]), number(j.from[1])),
                (Join::Hinge, None) => format!("pin {} {} {}", place(j.a), number(j.to[0]), number(j.to[1])),
                (Join::Rod, Some(b)) => format!("rod {} {}", place(j.a), place(b)),
                (Join::Rope, Some(b)) => format!("rope {} {} {}", place(j.a), place(b), number(j.length)),
                (Join::Rod | Join::Rope, None) => format!("hang {} {} {} {}", place(j.a), number(j.to[0]), number(j.to[1]), number(j.length)),
            };
            out.push_str(&line);
            out.push('\n');
        }
        out
    }

    /// A scene's words made the world: what was in it goes, and the scene's things take
    /// its place. If the words can't be read the world is left as it was, and what's wrong
    /// is said with its line.
    pub fn load(&mut self, text: &str) -> Result<(), String> {
        let mut fresh = World::new();
        // (The things in the order their lines came: a join names them by that.)
        let mut made: Vec<u32> = Vec::new();
        for (n, w) in lines(text, "scene")?.into_iter().skip(1) {
            let at = |why: String| format!("line {} of the scene: {}", n, why);
            match w[0].as_str() {
                join @ ("hinge" | "pin" | "rod" | "rope" | "hang") => {
                    let n_of = |k: usize| num(&w, k).map_err(at);
                    let thing = |k: usize| -> Result<u32, String> {
                        let which = num(&w, k).map_err(at)?;
                        made.get((which as usize).wrapping_sub(1)).copied().filter(|_| which >= 1.0 && which == libm::trunc(which)).ok_or_else(|| at(format!("there's no thing {} above this line to join", which)))
                    };
                    match join {
                        "hinge" => fresh.hinge(thing(1)?, thing(2)?, n_of(3)?, n_of(4)?),
                        "pin" => fresh.pin(thing(1)?, n_of(2)?, n_of(3)?),
                        "rod" => fresh.rod(thing(1)?, thing(2)?),
                        "rope" => fresh.rope(thing(1)?, thing(2)?, n_of(3)?),
                        _ => fresh.hang(thing(1)?, n_of(2)?, n_of(3)?, Some(n_of(4)?)),
                    }
                    .map_err(at)?;
                }
                "gravity" => fresh.gravity(num(&w, 1).map_err(at)?, num(&w, 2).map_err(at)?),
                "look" => fresh.camera = Camera::At([num(&w, 1).map_err(at)?, num(&w, 2).map_err(at)?]),
                form @ ("block" | "ball") => {
                    let kind = w.get(1).ok_or_else(|| at(String::from("what kind of thing it is comes after the first word, in quotes")))?;
                    let n_of = |k: usize| num(&w, k).map_err(at);
                    let (id, from) = if form == "block" { (fresh.block(kind, n_of(2)?, n_of(3)?, n_of(4)?, n_of(5)?).map_err(at)?, 6) } else { (fresh.ball(kind, n_of(2)?, n_of(3)?, n_of(4)?).map_err(at)?, 5) };
                    made.push(id);
                    for s in said(&w, from, 2).map_err(at)? {
                        match s {
                            Said::Turned(to) => fresh.turn(id, to),
                            Said::Moves(m) => fresh.set_moves(id, m),
                            Said::Upright => fresh.set_upright(id, true),
                            Said::Ghost => fresh.set_ghost(id, true),
                            Said::Colour(c) => fresh.look(id, |t| t.colour = c),
                            Said::Caption(words) => fresh.look(id, |t| t.caption = words),
                            Said::Picture(file) => fresh.look(id, |t| t.picture = file),
                            Said::Layer(l) => fresh.look(id, |t| t.layer = l),
                            Said::Hidden => fresh.look(id, |t| t.hidden = true),
                            Said::Bouncy(v) => fresh.set_bouncy(id, v),
                            Said::Grip(v) => fresh.set_grip(id, v),
                            Said::Heavy(v) => fresh.set_heavy(id, v),
                            Said::Spin(v) => fresh.spin(id, v),
                            Said::Speed(v) => fresh.go(id, v[0], v[1]),
                        }
                        .map_err(at)?;
                    }
                }
                other => return Err(at(format!("`{}` isn't something this Theos knows in a scene", other))),
            }
        }
        *self = fresh;
        Ok(())
    }
}

impl Space {
    /// The world as a scene's words.
    pub fn to_words(&self) -> String {
        let mut out = String::from("space 1\n");
        let g = self.gravity_now();
        out.push_str(&format!("gravity {} {} {}\n", number(g[0]), number(g[1]), number(g[2])));
        out.push_str(&format!("eye {} {} {}\n", number(self.eye[0]), number(self.eye[1]), number(self.eye[2])));
        out.push_str(&format!("look {} {} {}\n", number(self.at[0]), number(self.at[1]), number(self.at[2])));
        for (i, t) in self.all().iter().enumerate() {
            let b = self.body(i);
            let p = b.pos;
            let mut line = match t.form {
                Form::Solid { wide, deep, tall } => format!("block {} {} {} {} {} {} {}", quoted(&t.kind), number(p[0]), number(p[1]), number(p[2]), number(wide), number(deep), number(tall)),
                Form::Block { wide, tall } => format!("block {} {} {} {} {} 1 {}", quoted(&t.kind), number(p[0]), number(p[1]), number(p[2]), number(wide), number(tall)),
                Form::Ball { radius } => format!("ball {} {} {} {} {}", quoted(&t.kind), number(p[0]), number(p[1]), number(p[2]), number(radius)),
            };
            let turned = degrees(crate::math::rigid3::to_euler_xyz(b.rot)[2]);
            line.push_str(&about(t, b.bounce, b.grip, turned, degrees(b.spin[2])));
            if b.vel.iter().any(|v| v.abs() > 0.0005) {
                line.push_str(&format!(" speed {} {} {}", number(b.vel[0]), number(b.vel[1]), number(b.vel[2])));
            }
            out.push_str(&line);
            out.push('\n');
        }
        out
    }

    /// A scene's words made the world (see `World::load`).
    pub fn load(&mut self, text: &str) -> Result<(), String> {
        let mut fresh = Space::new();
        for (n, w) in lines(text, "space")?.into_iter().skip(1) {
            let at = |why: String| format!("line {} of the scene: {}", n, why);
            let three = |k: usize| -> Result<[f64; 3], String> { Ok([num(&w, k).map_err(at)?, num(&w, k + 1).map_err(at)?, num(&w, k + 2).map_err(at)?]) };
            match w[0].as_str() {
                "gravity" => fresh.gravity(three(1)?),
                "eye" => fresh.eye = three(1)?,
                "look" => fresh.at = three(1)?,
                form @ ("block" | "ball") => {
                    let kind = w.get(1).ok_or_else(|| at(String::from("what kind of thing it is comes after the first word, in quotes")))?;
                    let (id, from) = if form == "block" {
                        let size = three(5)?;
                        (fresh.block(kind, three(2)?, size[0], size[1], size[2]).map_err(at)?, 8)
                    } else {
                        (fresh.ball(kind, three(2)?, num(&w, 5).map_err(at)?).map_err(at)?, 6)
                    };
                    for s in said(&w, from, 3).map_err(at)? {
                        match s {
                            Said::Turned(to) => fresh.turn(id, to),
                            Said::Moves(m) => fresh.set_moves(id, m),
                            Said::Upright => fresh.set_upright(id, true),
                            Said::Ghost => fresh.set_ghost(id, true),
                            Said::Colour(c) => fresh.look(id, |t| t.colour = c),
                            Said::Caption(words) => fresh.look(id, |t| t.caption = words),
                            Said::Picture(file) => fresh.look(id, |t| t.picture = file),
                            Said::Layer(l) => fresh.look(id, |t| t.layer = l),
                            Said::Hidden => fresh.look(id, |t| t.hidden = true),
                            Said::Bouncy(v) => fresh.set_bouncy(id, v),
                            Said::Grip(v) => fresh.set_grip(id, v),
                            Said::Heavy(v) => fresh.set_heavy(id, v),
                            Said::Spin(v) => fresh.spin(id, v),
                            Said::Speed(v) => fresh.go(id, [v[0], v[1], v[2]]),
                        }
                        .map_err(at)?;
                    }
                }
                other => return Err(at(format!("`{}` isn't something this Theos knows in a scene", other))),
            }
        }
        *self = fresh;
        Ok(())
    }
}
