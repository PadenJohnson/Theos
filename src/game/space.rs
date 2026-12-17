//! The same world of things, in space: three numbers to a place, solid blocks and balls
//! that fall, tumble and stack (`math::rigid3`), and an eye that looks at them.
//!
//! It is `World` over again with depth. x goes across, y away from the eye, z up; a block
//! is as wide (x), deep (y) and tall (z) as it's told. Turning is about the upward
//! direction only for now. What a thing is besides its body (`Thing`) is the same record.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::{degrees, radians, tame, Form, Met3, Moves, Thing, FAR, SIZE_LEAST, SIZE_MOST, STEP, THINGS_MOST, UNIT};
use crate::math::rigid3::{self, about, to_euler_xyz, Body, M3, V3};

/// Something to draw: which thing, its outline, where its middle is and how it's turned.
#[derive(Clone, Debug, PartialEq)]
pub struct Draw3 {
    pub id: u32,
    pub form: Form,
    pub at: V3,
    pub turned: M3,
    pub colour: u32,
}

pub struct Space {
    bodies: rigid3::World,
    things: Vec<Thing>,
    next: u32,
    /// Where the eye is, and what it looks at.
    pub eye: V3,
    pub at: V3,
    /// The thing it follows, if it follows one (the eye keeps its distance from it).
    pub follows: Option<u32>,
    met: Vec<Met3>,
    pub steps: u64,
}

impl Default for Space {
    fn default() -> Space {
        Space::new()
    }
}

fn tame3(p: V3, most: f64) -> V3 {
    [tame(p[0], most), tame(p[1], most), tame(p[2], most)]
}

impl Space {
    /// An empty space, where things fall (600 a second faster every second), seen from in
    /// front and above.
    pub fn new() -> Space {
        let mut bodies = rigid3::World::with_unit([0.0, 0.0, -600.0], UNIT);
        bodies.substeps = bodies.substeps.min(8);
        bodies.sleeps = false;
        Space { bodies, things: Vec::new(), next: 1, eye: [0.0, -520.0, 300.0], at: [0.0, 0.0, 40.0], follows: None, met: Vec::new(), steps: 0 }
    }

    pub fn gravity(&mut self, g: V3) {
        self.bodies.gravity = tame3(g, 1.0e5);
        self.bodies.wake_all();
    }

    pub fn gravity_now(&self) -> V3 {
        self.bodies.gravity
    }

    pub fn count(&self) -> usize {
        self.things.len()
    }

    pub fn all(&self) -> &[Thing] {
        &self.things
    }

    fn body_of(form: Form, heavy: f64) -> Body {
        match form {
            Form::Solid { wide, deep, tall } => Body::block([wide, deep, tall], heavy),
            Form::Ball { radius } => Body::ball(radius, heavy),
            // (A flat block has no depth of its own: a slab one deep.)
            Form::Block { wide, tall } => Body::block([wide, 1.0, tall], heavy),
        }
    }

    fn make(&mut self, kind: &str, form: Form, at: V3) -> Result<u32, String> {
        if self.things.len() >= THINGS_MOST {
            return Err(format!("the world has {} things in it already, which is as many as it holds: some must be taken away first", THINGS_MOST));
        }
        self.bodies.add(Self::body_of(form, 1.0).at(tame3(at, FAR)).surface(0.6, 0.1));
        let id = self.next;
        self.next += 1;
        self.things.push(Thing { id, kind: kind.chars().take(60).collect(), form, moves: Moves::Free, upright: false, ghost: false, colour: 0x8A8F98, caption: String::new(), layer: 0, hidden: false, heavy: 1.0, picture: String::new() });
        Ok(id)
    }

    /// A block: its kind, where its middle is, how wide (across), deep (away) and tall.
    pub fn block(&mut self, kind: &str, at: V3, wide: f64, deep: f64, tall: f64) -> Result<u32, String> {
        let size = |v: f64| tame(v, SIZE_MOST).abs().max(SIZE_LEAST);
        self.make(kind, Form::Solid { wide: size(wide), deep: size(deep), tall: size(tall) }, at)
    }

    pub fn ball(&mut self, kind: &str, at: V3, radius: f64) -> Result<u32, String> {
        self.make(kind, Form::Ball { radius: tame(radius, SIZE_MOST / 2.0).abs().max(SIZE_LEAST / 2.0) }, at)
    }

    fn place_of(&self, id: u32) -> Result<usize, String> {
        self.things.binary_search_by_key(&id, |t| t.id).map_err(|_| String::from("that thing isn't in the world any more (it was taken away)"))
    }

    pub fn there(&self, id: u32) -> bool {
        self.place_of(id).is_ok()
    }

    pub fn thing(&self, id: u32) -> Result<&Thing, String> {
        self.place_of(id).map(|i| &self.things[i])
    }

    pub fn take_away(&mut self, id: u32) -> Result<(), String> {
        let i = self.place_of(id)?;
        self.bodies.remove(i);
        self.things.remove(i);
        self.met.retain(|m| m.a != id && m.b != id);
        if self.follows == Some(id) {
            self.follows = None;
        }
        Ok(())
    }

    pub fn clear(&mut self) {
        while !self.things.is_empty() {
            self.bodies.remove(self.things.len() - 1);
            self.things.pop();
        }
        self.met.clear();
        self.follows = None;
    }

    fn weigh(&mut self, i: usize) {
        let t = &self.things[i];
        let fresh = Self::body_of(t.form, t.heavy);
        let held = t.moves != Moves::Free || t.ghost;
        let b = &mut self.bodies.bodies[i];
        b.kinematic = t.moves == Moves::Driven || (t.ghost && t.moves == Moves::Free);
        b.sensor = t.ghost;
        b.weigh_as(&fresh, !held, !t.upright);
        if t.moves == Moves::Fixed {
            b.vel = [0.0; 3];
            b.spin = [0.0; 3];
        }
        if t.upright {
            b.spin = [0.0; 3];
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

    pub fn set_heavy(&mut self, id: u32, times: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        self.things[i].heavy = if times.is_finite() { times.clamp(0.1, 1000.0) } else { 1.0 };
        self.weigh(i);
        Ok(())
    }

    pub fn set_bouncy(&mut self, id: u32, amount: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        self.bodies.bodies[i].bounce = tame(amount, 1.0).max(0.0);
        Ok(())
    }

    pub fn set_grip(&mut self, id: u32, amount: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        let grip = tame(amount, 4.0).max(0.0);
        self.bodies.bodies[i].grip = grip;
        self.bodies.bodies[i].slide = grip * 0.7;
        Ok(())
    }

    pub fn look(&mut self, id: u32, change: impl FnOnce(&mut Thing)) -> Result<(), String> {
        let i = self.place_of(id)?;
        change(&mut self.things[i]);
        Ok(())
    }

    pub fn at_of(&self, id: u32) -> Result<V3, String> {
        Ok(self.bodies.bodies[self.place_of(id)?].pos)
    }

    /// How far it has turned about the upward direction, in degrees.
    pub fn angle(&self, id: u32) -> Result<f64, String> {
        Ok(degrees(to_euler_xyz(self.bodies.bodies[self.place_of(id)?].rot)[2]))
    }

    pub fn speed(&self, id: u32) -> Result<V3, String> {
        Ok(self.bodies.bodies[self.place_of(id)?].vel)
    }

    pub fn put(&mut self, id: u32, at: V3) -> Result<(), String> {
        let i = self.place_of(id)?;
        let rot = self.bodies.bodies[i].rot;
        self.bodies.bodies[i].put(tame3(at, FAR), rot);
        self.bodies.wake(i);
        Ok(())
    }

    /// Turn it about the upward direction to an angle at once.
    pub fn turn(&mut self, id: u32, to: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        let at = self.bodies.bodies[i].pos;
        self.bodies.bodies[i].put(at, about([0.0, 0.0, 1.0], radians(to)));
        self.bodies.wake(i);
        Ok(())
    }

    pub fn go(&mut self, id: u32, v: V3) -> Result<(), String> {
        let i = self.place_of(id)?;
        if self.things[i].moves != Moves::Fixed {
            self.bodies.bodies[i].vel = tame3(v, 1.0e5);
            self.bodies.wake(i);
        }
        Ok(())
    }

    pub fn push(&mut self, id: u32, v: V3) -> Result<(), String> {
        let now = self.speed(id)?;
        let v = tame3(v, 1.0e5);
        self.go(id, [now[0] + v[0], now[1] + v[1], now[2] + v[2]])
    }

    /// How fast it turns about the upward direction from now (degrees a second).
    pub fn spin(&mut self, id: u32, by: f64) -> Result<(), String> {
        let i = self.place_of(id)?;
        if self.things[i].moves != Moves::Fixed && !self.things[i].upright {
            self.bodies.bodies[i].spin = [0.0, 0.0, radians(tame(by, 1.0e5))];
            self.bodies.wake(i);
        }
        Ok(())
    }

    pub fn advance(&mut self) {
        self.bodies.step(STEP);
        self.steps += 1;
        self.met.clear();
        for h in &self.bodies.hits {
            let (Some(a), Some(b)) = (self.things.get(h.a), self.things.get(h.b)) else { continue };
            self.met.push(Met3 { a: a.id, b: b.id, way: h.normal, speed: h.speed });
        }
        // (As in the flat world: the pairs the physics leaves alone, which a game asks about.)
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
                let d = [ba.pos[0] - bb.pos[0], ba.pos[1] - bb.pos[1], ba.pos[2] - bb.pos[2]];
                if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > reach * reach {
                    continue;
                }
                if let Some(t) = rigid3::touching(ba, bb, 0.0).first() {
                    self.met.push(Met3 { a: a.id, b: b.id, way: t.0, speed: 0.0 });
                }
            }
        }
    }

    fn reach(form: Form) -> f64 {
        match form {
            Form::Ball { radius } => radius,
            Form::Solid { wide, deep, tall } => real::sqrt(wide * wide + deep * deep + tall * tall) / 2.0,
            Form::Block { wide, tall } => real::sqrt(wide * wide + 1.0 + tall * tall) / 2.0,
        }
    }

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

    pub fn touches(&self, a: u32, b: u32) -> Result<bool, String> {
        self.place_of(a)?;
        self.place_of(b)?;
        Ok(self.met.iter().any(|m| (m.a == a && m.b == b) || (m.a == b && m.b == a)))
    }

    pub fn on_ground(&self, id: u32) -> Result<bool, String> {
        let i = self.place_of(id)?;
        if self.bodies.bodies[i].asleep && self.things[i].moves == Moves::Free {
            return Ok(true);
        }
        let g = self.bodies.gravity;
        let size = real::sqrt(g[0] * g[0] + g[1] * g[1] + g[2] * g[2]);
        let down = if size > 1.0e-9 { [g[0] / size, g[1] / size, g[2] / size] } else { [0.0, 0.0, -1.0] };
        Ok(self.met.iter().any(|m| {
            let (other, way) = if m.a == id {
                (m.b, m.way)
            } else if m.b == id {
                (m.a, [-m.way[0], -m.way[1], -m.way[2]])
            } else {
                return false;
            };
            way[0] * down[0] + way[1] * down[1] + way[2] * down[2] > 0.6 && self.thing(other).is_ok_and(|t| !t.ghost)
        }))
    }

    pub fn bump(&self, id: u32) -> Result<f64, String> {
        self.place_of(id)?;
        Ok(self.met.iter().filter(|m| m.a == id || m.b == id).map(|m| m.speed).fold(0.0, f64::max))
    }

    pub fn things(&self, kind: &str) -> Vec<u32> {
        self.things.iter().filter(|t| t.kind == kind).map(|t| t.id).collect()
    }

    /// Where the eye is and what it looks at now (following a thing, it keeps the
    /// distance it was given from where it looked).
    pub fn view(&self) -> (V3, V3) {
        match self.follows.and_then(|id| self.at_of(id).ok()) {
            Some(p) => ([p[0] + self.eye[0] - self.at[0], p[1] + self.eye[1] - self.at[1], p[2] + self.eye[2] - self.at[2]], p),
            None => (self.eye, self.at),
        }
    }

    /// Everything that's to be seen.
    pub fn draws(&self) -> Vec<Draw3> {
        let mut out = Vec::new();
        for (i, t) in self.things.iter().enumerate() {
            if t.hidden {
                continue;
            }
            let b = &self.bodies.bodies[i];
            out.push(Draw3 { id: t.id, form: t.form, at: b.pos, turned: b.matrix(), colour: t.colour });
        }
        out
    }

    /// The parts of a scene's line that are about the body (for `scene.rs`).
    pub(super) fn body(&self, i: usize) -> &Body {
        &self.bodies.bodies[i]
    }
}
