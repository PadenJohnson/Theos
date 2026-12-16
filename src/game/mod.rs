//! The game layer: a world of things, for games made on Theos.
//!
//! It stands on the mathematics core and under Bravo:
//!
//! - **Below it**, `math::rigid`: solid bodies in a plane that fall, slide, roll, stack and
//!   bounce. A thing here is one of its bodies, with what a game wants to know besides: what
//!   kind of thing it is (a word of the game's own: "coin", "wall"), what it looks like, and
//!   how the game means it to behave (fixed, upright, a ghost, driven).
//! - **Above it**, Bravo's `game` sub-language (`bravo/play.rs`), which is these functions by
//!   other names; and, to come, a game studio: an app that puts things in a scene by hand
//!   and saves it. For that the whole world can be written as words and read back
//!   (`scene.rs`), so a scene made in a studio and a world made by a program are the same
//!   thing.
//!
//! Nothing here draws. `World::draws` says what there is to draw and where (`Draw`), and
//! whoever shows the game draws it: Bravo's paper in the editor and the program window,
//! a list of lines in `tools/bravotest`.
//!
//! Like the mathematics core and Bravo it uses nothing of the kernel (`alloc` and `libm`),
//! so the same code runs in Theos's apps and in the tools that check it.
//!
//! Lengths are in dots, times in seconds, y goes down (as on Bravo's paper), angles are in
//! degrees, clockwise. `UNIT` dots are taken to be a metre where the physics needs to know
//! what counts as near, slow or fast.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::math::rigid::{self, Body, V2};

pub mod scene;
pub mod space;

/// How many dots make a metre, for the physics' own thresholds (what's near enough to
/// touch, slow enough to sleep).
pub const UNIT: f64 = 50.0;
/// How much time `advance` moves the world on by: a frame, a fiftieth of a second.
pub const STEP: f64 = 1.0 / 50.0;
/// The most things a world holds, and the biggest and smallest a thing can be (dots).
pub const THINGS_MOST: usize = 2000;
pub(crate) const SIZE_MOST: f64 = 4000.0;
pub(crate) const SIZE_LEAST: f64 = 1.0;
/// How far from the middle anything may be put (dots).
pub(crate) const FAR: f64 = 1.0e6;

/// A thing's outline.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    Block { wide: f64, tall: f64 },
    Ball { radius: f64 },
    /// In space: a block with depth (across, away, up).
    Solid { wide: f64, deep: f64, tall: f64 },
}

/// How a thing moves.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Moves {
    /// As things do: it falls, is pushed, comes to rest.
    Free,
    /// Never: the ground, a wall.
    Fixed,
    /// As the game says and no other way (a lift, a paddle): it pushes what it meets.
    Driven,
}

/// One thing in the world, besides its body.
#[derive(Clone, Debug)]
pub struct Thing {
    /// Its number, which no other thing of this world ever has (a thing that's taken away
    /// takes its number with it).
    pub id: u32,
    /// What kind of thing the game says it is.
    pub kind: String,
    pub form: Form,
    pub moves: Moves,
    /// It never turns (a figure that stands on its feet whatever bumps it).
    pub upright: bool,
    /// Other things pass through it; what touches it is still told (a coin, a doorway).
    pub ghost: bool,
    pub colour: u32,
    /// Words drawn on it.
    pub caption: String,
    /// What's drawn over what: higher layers on top, things made later over earlier ones
    /// of the same layer.
    pub layer: i32,
    pub hidden: bool,
    /// How many times as heavy as a thing of its size usually is.
    pub heavy: f64,
    /// A picture shown on it in place of its plain shape: a file's name (none: empty).
    /// Whoever draws the world finds the file; the picture is sized and turned with the
    /// thing.
    pub picture: String,
}

/// How two things are joined.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Join {
    /// They turn about a point they share (a door on its hinge, a wheel on its axle). The
    /// two don't bump into each other.
    Hinge,
    /// Their middles stay as far apart as they were (a rod).
    Rod,
    /// Their middles can come nearer, but no further apart than so far (a rope).
    Rope,
}

/// A join as a game sees it: of what kind, which thing, which other (none: the world
/// itself), and where its two ends are now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joined {
    pub join: Join,
    pub a: u32,
    pub b: Option<u32>,
    pub from: V2,
    pub to: V2,
    /// A rod's or a rope's length.
    pub length: f64,
}

/// The most joins a world can have.
pub const JOINS_MOST: usize = 4000;

/// Two things that met during the last `advance`: which, which way from the first to the
/// second, and how fast they came together (dots a second).
#[derive(Clone, Copy, Debug)]
pub struct Met {
    pub a: u32,
    pub b: u32,
    pub way: V2,
    pub speed: f64,
}

/// The same in space.
#[derive(Clone, Copy, Debug)]
pub struct Met3 {
    pub a: u32,
    pub b: u32,
    pub way: [f64; 3],
    pub speed: f64,
}

/// What the game looks at: a point kept in the middle of the picture, or a thing followed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Camera {
    /// The world's (0, 0) at the picture's top left corner.
    Still,
    At(V2),
    Follows(u32),
}

/// Something to draw, where it is in the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Draw {
    pub id: u32,
    pub outline: Outline,
    pub colour: u32,
    pub caption: String,
    /// Its middle (where the caption goes).
    pub middle: V2,
    /// The picture to show on it (none: empty), with how wide and tall the thing is and
    /// how far it's turned (degrees), which is how big and which way up the picture goes.
    pub picture: String,
    pub size: V2,
    pub turned: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outline {
    /// A rod or a rope between two things (or a thing and a point of the world): its ends.
    Line(V2, V2),
    /// A block's four corners, in order round it.
    Corners([V2; 4]),
    /// A ball: its middle, its radius, and how far it has turned (degrees), for a mark
    /// that shows it rolling.
    Round(V2, f64, f64),
}

pub struct World {
    bodies: rigid::World,
    /// `things[i]` is `bodies.bodies[i]`.
    things: Vec<Thing>,
    next: u32,
    pub camera: Camera,
    met: Vec<Met>,
    /// How many times the world has been advanced.
    pub steps: u64,
}

impl Default for World {
    fn default() -> World {
        World::new()
    }
}

/// A number as a game gives it, made safe: something finite, no further than `most` from 0.
pub(crate) fn tame(v: f64, most: f64) -> f64 {
    if v.is_finite() {
        v.clamp(-most, most)
    } else {
        0.0
    }
}

pub(crate) fn radians(degrees: f64) -> f64 {
    tame(degrees, 1.0e9) * core::f64::consts::PI / 180.0
}

pub(crate) fn degrees(radians: f64) -> f64 {
    radians * 180.0 / core::f64::consts::PI
}

impl World {
    /// An empty world, where things fall (600 dots a second faster every second).
    pub fn new() -> World {
        let mut bodies = rigid::World::with_unit([0.0, 600.0], UNIT);
        // (Fewer small steps than the pinball table needs: a game's things are few and big.
        // And nothing sleeps: a thing at rest on another still touches it, and a game asks.)
        bodies.substeps = 8;
        bodies.sleeps = false;
        World { bodies, things: Vec::new(), next: 1, camera: Camera::Still, met: Vec::new(), steps: 0 }
    }

    /// Which way things fall and how fast they gather speed (dots a second, every second);
    /// (0, 0) for a world seen from above.
    pub fn gravity(&mut self, x: f64, y: f64) {
        self.bodies.gravity = [tame(x, 1.0e5), tame(y, 1.0e5)];
        for i in 0..self.things.len() {
            self.bodies.wake(i);
        }
    }

    pub fn gravity_now(&self) -> V2 {
        self.bodies.gravity
    }

    pub fn count(&self) -> usize {
        self.things.len()
    }

    /// Every thing, in the order they were made.
    pub fn all(&self) -> &[Thing] {
        &self.things
    }

    // ---- making and taking away -------------------------------------------------------------

    fn make(&mut self, kind: &str, form: Form, x: f64, y: f64) -> Result<u32, String> {
        if self.things.len() >= THINGS_MOST {
            return Err(format!("the world has {} things in it already, which is as many as it holds: some must be taken away first", THINGS_MOST));
        }
        let body = Self::body_of(form, 1.0);
        self.bodies.add(body.at(tame(x, FAR), tame(y, FAR)).surface(0.6, 0.1));
        let id = self.next;
        self.next += 1;
        self.things.push(Thing {
            id,
            kind: kind.chars().take(60).collect(),
            form,
            moves: Moves::Free,
            upright: false,
            ghost: false,
            colour: 0x8A8F98,
            caption: String::new(),
            layer: 0,
            hidden: false,
            heavy: 1.0,
            picture: String::new(),
        });
        Ok(id)
    }

    fn body_of(form: Form, heavy: f64) -> Body {
        match form {
            Form::Block { wide, tall } | Form::Solid { wide, tall, .. } => Body::rect(wide, tall, heavy),
            Form::Ball { radius } => Body::circle(radius, heavy),
        }
    }

    /// A block: what kind of thing it is, where its middle is, how wide and how tall.
    pub fn block(&mut self, kind: &str, x: f64, y: f64, wide: f64, tall: f64) -> Result<u32, String> {
        let size = |v: f64| tame(v, SIZE_MOST).abs().max(SIZE_LEAST);
        self.make(kind, Form::Block { wide: size(wide), tall: size(tall) }, x, y)
    }

    /// A ball: what kind of thing it is, where its middle is, its radius.
    pub fn ball(&mut self, kind: &str, x: f64, y: f64, radius: f64) -> Result<u32, String> {
        self.make(kind, Form::Ball { radius: tame(radius, SIZE_MOST / 2.0).abs().max(SIZE_LEAST / 2.0) }, x, y)
    }

    /// Where a thing is among the things, by its number.
    fn place_of(&self, id: u32) -> Result<usize, String> {
        // (Numbers only go up, so the things are in their order.)
        self.things.binary_search_by_key(&id, |t| t.id).map_err(|_| String::from("that thing isn't in the world any more (it was taken away)"))
    }

    /// Is the thing still in the world?
    pub fn there(&self, id: u32) -> bool {
        self.place_of(id).is_ok()
    }

    pub fn thing(&self, id: u32) -> Result<&Thing, String> {
        self.place_of(id).map(|i| &self.things[i])
    }

    /// Take a thing out of the world.
    pub fn take_away(&mut self, id: u32) -> Result<(), String> {
        let i = self.place_of(id)?;
        self.bodies.remove(i);
        self.things.remove(i);
        self.met.retain(|m| m.a != id && m.b != id);
        if self.camera == Camera::Follows(id) {
            self.camera = Camera::Still;
        }
        Ok(())
    }

    /// Everything out of the world (its gravity and what it looks at stay).
    pub fn clear(&mut self) {
        while !self.things.is_empty() {
            self.bodies.remove(self.things.len() - 1);
            self.things.pop();
        }
        self.met.clear();
        if matches!(self.camera, Camera::Follows(_)) {
            self.camera = Camera::Still;
        }
    }

    // ---- things joined ------------------------------------------------------------------------

    fn join(&mut self, link: rigid::Link, a: usize, at_a: V2, b: Option<usize>, at_b: V2) -> Result<(), String> {
        if self.bodies.joints.len() >= JOINS_MOST {
            return Err(String::from("a world can have 4,000 joins at the most"));
        }
        self.bodies.join(rigid::Joint::new(link, a, at_a, b, at_b));
        Ok(())
    }

    fn two(&self, a: u32, b: u32) -> Result<(usize, usize), String> {
        let (ia, ib) = (self.place_of(a)?, self.place_of(b)?);
        if ia == ib {
            return Err(String::from("a thing can't be joined to itself"));
        }
        Ok((ia, ib))
    }

    /// Two things joined at a point of the world: each turns about it, and they stay
    /// together there.
    pub fn hinge(&mut self, a: u32, b: u32, x: f64, y: f64) -> Result<(), String> {
        let (ia, ib) = self.two(a, b)?;
        let p = [tame(x, FAR), tame(y, FAR)];
        let (at_a, at_b) = (self.bodies.bodies[ia].local(p), self.bodies.bodies[ib].local(p));
        self.join(rigid::Link::Pin, ia, at_a, Some(ib), at_b)
    }

    /// A thing pinned to the world itself at a point: it turns about it and goes nowhere.
    pub fn pin(&mut self, a: u32, x: f64, y: f64) -> Result<(), String> {
        let ia = self.place_of(a)?;
        let p = [tame(x, FAR), tame(y, FAR)];
        let at_a = self.bodies.bodies[ia].local(p);
        self.join(rigid::Link::Pin, ia, at_a, None, p)
    }

    /// Two things' middles kept as far apart as they are now.
    pub fn rod(&mut self, a: u32, b: u32) -> Result<(), String> {
        let (ia, ib) = self.two(a, b)?;
        let (pa, pb) = (self.bodies.bodies[ia].pos, self.bodies.bodies[ib].pos);
        let far = libm::hypot(pb[0] - pa[0], pb[1] - pa[1]);
        self.join(rigid::Link::Rod(far), ia, [0.0, 0.0], Some(ib), [0.0, 0.0])
    }

    /// Two things' middles kept no further apart than so far.
    pub fn rope(&mut self, a: u32, b: u32, length: f64) -> Result<(), String> {
        let (ia, ib) = self.two(a, b)?;
        self.join(rigid::Link::Rope(tame(length, FAR).max(0.0)), ia, [0.0, 0.0], Some(ib), [0.0, 0.0])
    }

    /// A thing hung from a point of the world by a rope as long as it's far from it now
    /// (`length`: or so long).
    pub fn hang(&mut self, a: u32, x: f64, y: f64, length: Option<f64>) -> Result<(), String> {
        let ia = self.place_of(a)?;
        let p = [tame(x, FAR), tame(y, FAR)];
        let at = self.bodies.bodies[ia].pos;
        let far = length.map_or(libm::hypot(p[0] - at[0], p[1] - at[1]), |l| tame(l, FAR).max(0.0));
        self.join(rigid::Link::Rope(far), ia, [0.0, 0.0], None, p)
    }

    /// Everything a thing is joined to, let go of.
    pub fn let_go(&mut self, a: u32) -> Result<(), String> {
        let ia = self.place_of(a)?;
        self.bodies.joints.retain(|j| j.a != ia && j.b != Some(ia));
        Ok(())
    }

    /// Every join there is, with where its ends are now.
    pub fn joined(&self) -> Vec<Joined> {
        self.bodies
            .joints
            .iter()
            .filter_map(|j| {
                let a = self.bodies.bodies.get(j.a)?;
                let from = a.world(j.at_a);
                let (b, to) = match j.b {
                    Some(ib) => (Some(self.things.get(ib)?.id), self.bodies.bodies.get(ib)?.world(j.at_b)),
                    None => (None, j.at_b),
                };
                let (join, length) = match j.link {
                    rigid::Link::Pin => (Join::Hinge, 0.0),
                    rigid::Link::Rod(l) => (Join::Rod, l),
                    rigid::Link::Rope(l) => (Join::Rope, l),
                };
                Some(Joined { join, a: self.things.get(j.a)?.id, b, from, to, length })
            })
            .collect()
    }

    // ---- how a thing behaves -------------------------------------------------------------------

    /// The body's mass put right for what the thing now is.
    fn weigh(&mut self, i: usize) {
        let t = &self.things[i];
        let fresh = Self::body_of(t.form, t.heavy);
        let b = &mut self.bodies.bodies[i];
        // (A ghost is moved by the game alone: with nothing to stand on it would fall for ever.)
        let held = t.moves != Moves::Free || t.ghost;
        b.kinematic = t.moves == Moves::Driven || (t.ghost && t.moves == Moves::Free);
        b.sensor = t.ghost;
        b.inv_mass = if held { 0.0 } else { fresh.inv_mass };
        b.inv_inertia = if held || t.upright { 0.0 } else { fresh.inv_inertia };
        if t.moves == Moves::Fixed {
            b.vel = [0.0, 0.0];
            b.spin = 0.0;
        }
        if t.upright {
            b.spin = 0.0;
        }
        self.bodies.wake(i);
    }

    pub fn set_moves(&mut self, id: u32, moves: Moves) -> Result<(), String> {
        let i = self.place_of(id)?;
        self.things[i].moves = moves;
        self.weigh(i);
        Ok(())
    }

    pub fn set_upright(&mut self, id: u32, on: bool) -> Result<(), String> {
        let i = self.place_of(id)?;
        self.things[i].upright = on;
        self.weigh(i);
        Ok(())
    }

    pub fn set_ghost(&mut self, id: u32, on: bool) -> Result<(), String> {
        let i = self.place_of(id)?;
        self.things[i].ghost = on;
        self.weigh(i);
        Ok(())
    }

    /// A thing made another size: a block so wide and so tall, a ball as wide across
    /// (its height isn't asked). It stays where it is, turned as it was.
    pub fn resize(&mut self, id: u32, wide: f64, tall: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        let size = |v: f64| tame(v, SIZE_MOST).abs().max(SIZE_LEAST);
        let form = match self.things[i].form {
            Form::Ball { .. } => Form::Ball { radius: size(wide) / 2.0 },
            Form::Block { .. } => Form::Block { wide: size(wide), tall: size(tall) },
            solid @ Form::Solid { .. } => solid,
        };
        self.things[i].form = form;
        self.bodies.bodies[i].shape = Self::body_of(form, 1.0).shape;
        self.weigh(i);
        Ok(())
    }

    /// What kind of thing it is, said anew.
    pub fn rename(&mut self, id: u32, kind: &str) -> Result<(), String> {
        let i = self.place_of(id)?;
        self.things[i].kind = kind.chars().take(60).collect();
        Ok(())
    }

    /// How much of its speed it keeps when it bounces, and how well it holds on.
    pub fn bouncy(&self, id: u32) -> Result<f64, String> {
        Ok(self.bodies.bodies[self.place_of(id)?].bounce)
    }

    pub fn grip(&self, id: u32) -> Result<f64, String> {
        Ok(self.bodies.bodies[self.place_of(id)?].grip)
    }

    /// How many times as heavy as usual for its size (a tenth to a thousand).
    pub fn set_heavy(&mut self, id: u32, times: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        self.things[i].heavy = if times.is_finite() { times.clamp(0.1, 1000.0) } else { 1.0 };
        self.weigh(i);
        Ok(())
    }

    /// How much of its speed it keeps when it bounces (0: none, 1: all).
    pub fn set_bouncy(&mut self, id: u32, amount: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        self.bodies.bodies[i].bounce = tame(amount, 1.0).max(0.0);
        Ok(())
    }

    /// How well it holds on to what it touches (0: like ice, 1: like rubber).
    pub fn set_grip(&mut self, id: u32, amount: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        let grip = tame(amount, 4.0).max(0.0);
        self.bodies.bodies[i].grip = grip;
        self.bodies.bodies[i].slide = grip * 0.7;
        Ok(())
    }

    /// Its look, changed by whoever is given it.
    pub fn look(&mut self, id: u32, change: impl FnOnce(&mut Thing)) -> Result<(), String> {
        let i = self.place_of(id)?;
        change(&mut self.things[i]);
        self.things[i].caption = self.things[i].caption.chars().take(200).collect();
        // (A picture's name is a file's name and nothing more: no folders, no odd signs.)
        let name: String = self.things[i].picture.chars().filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | ':' | '"')).take(100).collect();
        self.things[i].picture = name;
        Ok(())
    }

    // ---- where a thing is, and how fast ------------------------------------------------------

    pub fn at(&self, id: u32) -> Result<V2, String> {
        Ok(self.bodies.bodies[self.place_of(id)?].pos)
    }

    /// How far it has turned, in degrees.
    pub fn angle(&self, id: u32) -> Result<f64, String> {
        Ok(degrees(self.bodies.bodies[self.place_of(id)?].angle))
    }

    pub fn speed(&self, id: u32) -> Result<V2, String> {
        Ok(self.bodies.bodies[self.place_of(id)?].vel)
    }

    /// Put it somewhere at once (nothing is pushed on the way).
    pub fn put(&mut self, id: u32, x: f64, y: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        let angle = self.bodies.bodies[i].angle;
        self.bodies.bodies[i].place([tame(x, FAR), tame(y, FAR)], angle);
        self.bodies.wake(i);
        Ok(())
    }

    /// Turn it to an angle at once.
    pub fn turn(&mut self, id: u32, to: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        let pos = self.bodies.bodies[i].pos;
        self.bodies.bodies[i].place(pos, radians(to));
        self.bodies.wake(i);
        Ok(())
    }

    /// The speed it goes at from now (dots a second). A fixed thing stays where it is.
    pub fn go(&mut self, id: u32, x: f64, y: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        if self.things[i].moves != Moves::Fixed {
            self.bodies.bodies[i].vel = [tame(x, 1.0e5), tame(y, 1.0e5)];
            self.bodies.wake(i);
        }
        Ok(())
    }

    /// Speed added to what it has (a kick, a jump).
    pub fn push(&mut self, id: u32, x: f64, y: f64) -> Result<(), String> {
        let v = self.speed(id)?;
        self.go(id, v[0] + tame(x, 1.0e5), v[1] + tame(y, 1.0e5))
    }

    /// How fast it turns from now (degrees a second).
    pub fn spin(&mut self, id: u32, by: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        if self.things[i].moves != Moves::Fixed && !self.things[i].upright {
            self.bodies.bodies[i].spin = radians(tame(by, 1.0e5));
            self.bodies.wake(i);
        }
        Ok(())
    }

    // ---- time ---------------------------------------------------------------------------------

    /// The world a frame later: everything moved, and what met what worked out.
    pub fn advance(&mut self) {
        self.bodies.step(STEP);
        self.steps += 1;
        self.met.clear();
        for h in &self.bodies.hits {
            let (Some(a), Some(b)) = (self.things.get(h.a), self.things.get(h.b)) else { continue };
            self.met.push(Met { a: a.id, b: b.id, way: h.normal, speed: h.speed });
        }
        // The physics only looks at pairs one of which forces can move. A game also wants
        // to know when something it drives reaches a ghost, a wall or another driven thing
        // (a cart over a coin, a lift at its stop): those pairs are looked at here.
        let held: Vec<usize> = (0..self.things.len()).filter(|&i| !self.bodies.bodies[i].moves()).collect();
        for (n, &i) in held.iter().enumerate() {
            for &j in &held[n + 1..] {
                let (a, b) = (&self.things[i], &self.things[j]);
                let lively = |t: &Thing| t.ghost || t.moves == Moves::Driven;
                if !(lively(a) || lively(b)) {
                    continue;
                }
                let (ba, bb) = (&self.bodies.bodies[i], &self.bodies.bodies[j]);
                let reach = Self::reach(a.form) + Self::reach(b.form);
                let (dx, dy) = (ba.pos[0] - bb.pos[0], ba.pos[1] - bb.pos[1]);
                if dx * dx + dy * dy > reach * reach {
                    continue;
                }
                if let Some(t) = rigid::touching(ba, bb, 0.0).first() {
                    self.met.push(Met { a: a.id, b: b.id, way: t.0, speed: 0.0 });
                }
            }
        }
    }

    /// How far from its middle a thing reaches.
    fn reach(form: Form) -> f64 {
        match form {
            Form::Ball { radius } => radius,
            Form::Block { wide, tall } | Form::Solid { wide, tall, .. } => libm::sqrt(wide * wide + tall * tall) / 2.0,
        }
    }

    /// What met during the last `advance`.
    pub fn met(&self) -> &[Met] {
        &self.met
    }

    // ---- asking -------------------------------------------------------------------------------

    /// The things of a kind that the thing met during the last `advance` (each once).
    pub fn touching(&self, id: u32, kind: &str) -> Result<Vec<u32>, String> {
        self.place_of(id)?;
        let mut out: Vec<u32> = Vec::new();
        for m in &self.met {
            let other = if m.a == id {
                m.b
            } else if m.b == id {
                m.a
            } else {
                continue;
            };
            if !out.contains(&other) && self.thing(other).is_ok_and(|t| t.kind == kind) {
                out.push(other);
            }
        }
        out.sort_unstable();
        Ok(out)
    }

    /// Did these two meet during the last `advance`?
    pub fn touches(&self, a: u32, b: u32) -> Result<bool, String> {
        self.place_of(a)?;
        self.place_of(b)?;
        Ok(self.met.iter().any(|m| (m.a == a && m.b == b) || (m.a == b && m.b == a)))
    }

    /// Is something solid under it, holding it up? (Something it met below it during the
    /// last `advance`; a thing that has come to rest and gone still counts as held up.)
    pub fn on_ground(&self, id: u32) -> Result<bool, String> {
        let i = self.place_of(id)?;
        if self.bodies.bodies[i].asleep && self.things[i].moves == Moves::Free {
            return Ok(true);
        }
        let g = self.bodies.gravity;
        let size = libm::sqrt(g[0] * g[0] + g[1] * g[1]);
        // (Down is the way things fall; in a world without falling, down the picture.)
        let down = if size > 1.0e-9 { [g[0] / size, g[1] / size] } else { [0.0, 1.0] };
        Ok(self.met.iter().any(|m| {
            let (other, way) = if m.a == id {
                (m.b, m.way)
            } else if m.b == id {
                (m.a, [-m.way[0], -m.way[1]])
            } else {
                return false;
            };
            way[0] * down[0] + way[1] * down[1] > 0.6 && self.thing(other).is_ok_and(|t| !t.ghost)
        }))
    }

    /// How fast the thing's hardest meeting of the last `advance` was (dots a second): for
    /// a sound as loud as the bump.
    pub fn bump(&self, id: u32) -> Result<f64, String> {
        self.place_of(id)?;
        Ok(self.met.iter().filter(|m| m.a == id || m.b == id).map(|m| m.speed).fold(0.0, f64::max))
    }

    /// Every thing of a kind, in the order they were made.
    pub fn things(&self, kind: &str) -> Vec<u32> {
        self.things.iter().filter(|t| t.kind == kind).map(|t| t.id).collect()
    }

    /// The thing at a place in the world: the one drawn on top, if there are several.
    pub fn thing_at(&self, x: f64, y: f64) -> Option<u32> {
        let p = [tame(x, FAR), tame(y, FAR)];
        let mut found: Option<(i32, u32)> = None;
        for (i, t) in self.things.iter().enumerate() {
            if !t.hidden && self.bodies.bodies[i].contains(p) && found.is_none_or(|f| t.layer >= f.0) {
                found = Some((t.layer, t.id));
            }
        }
        found.map(|f| f.1)
    }

    // ---- what there is to draw -----------------------------------------------------------------

    /// Where the world's (0, 0) is in a picture this big, for what the game looks at.
    pub fn origin(&self, wide: f64, tall: f64) -> V2 {
        let middle = match self.camera {
            Camera::Still => return [0.0, 0.0],
            Camera::At(p) => p,
            Camera::Follows(id) => self.at(id).unwrap_or([wide / 2.0, tall / 2.0]),
        };
        [wide / 2.0 - middle[0], tall / 2.0 - middle[1]]
    }

    /// Everything that's to be seen in a picture this big, bottom layer first.
    pub fn draws(&self, wide: f64, tall: f64) -> Vec<Draw> {
        let o = self.origin(wide, tall);
        let mut order: Vec<usize> = (0..self.things.len()).filter(|&i| !self.things[i].hidden).collect();
        order.sort_by_key(|&i| self.things[i].layer);
        let mut out = Vec::new();
        for i in order {
            let (t, b) = (&self.things[i], &self.bodies.bodies[i]);
            let middle = [b.pos[0] + o[0], b.pos[1] + o[1]];
            let outline = match t.form {
                Form::Ball { radius } => {
                    if middle[0] + radius < 0.0 || middle[0] - radius > wide || middle[1] + radius < 0.0 || middle[1] - radius > tall {
                        continue;
                    }
                    Outline::Round(middle, radius, degrees(b.angle))
                }
                Form::Block { .. } | Form::Solid { .. } => {
                    let c = b.corners();
                    if c.len() != 4 {
                        continue;
                    }
                    let c = [[c[0][0] + o[0], c[0][1] + o[1]], [c[1][0] + o[0], c[1][1] + o[1]], [c[2][0] + o[0], c[2][1] + o[1]], [c[3][0] + o[0], c[3][1] + o[1]]];
                    // (Wholly off the picture: nothing to draw.)
                    if c.iter().all(|p| p[0] < 0.0) || c.iter().all(|p| p[0] > wide) || c.iter().all(|p| p[1] < 0.0) || c.iter().all(|p| p[1] > tall) {
                        continue;
                    }
                    Outline::Corners(c)
                }
            };
            let size = match t.form {
                Form::Ball { radius } => [radius * 2.0, radius * 2.0],
                Form::Block { wide, tall } | Form::Solid { wide, tall, .. } => [wide, tall],
            };
            out.push(Draw { id: t.id, outline, colour: t.colour, caption: t.caption.clone(), middle, picture: t.picture.clone(), size, turned: degrees(b.angle) });
        }
        // Rods and ropes, over the things they join (unless both ends are hidden), and a
        // mark where a hinge is.
        let hidden = |id: Option<u32>| id.is_none_or(|id| self.thing(id).map_or(true, |t| t.hidden));
        for j in self.joined() {
            if hidden(Some(j.a)) && hidden(j.b) {
                continue;
            }
            let (from, to) = ([j.from[0] + o[0], j.from[1] + o[1]], [j.to[0] + o[0], j.to[1] + o[1]]);
            let outline = match j.join {
                Join::Hinge => Outline::Round(from, 3.0, 0.0),
                Join::Rod | Join::Rope => Outline::Line(from, to),
            };
            out.push(Draw { id: 0, outline, colour: 0x4A5260, caption: String::new(), middle: from, picture: String::new(), size: [0.0, 0.0], turned: 0.0 });
        }
        out
    }
}
