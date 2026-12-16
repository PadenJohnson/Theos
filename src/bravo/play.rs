//! The `game` and `game3d` sub-languages, carried out: each word handed to the world it's
//! about (`crate::game`: a flat world of things, and the same in space).
//!
//! Whoever runs a program keeps the worlds and calls these (`Host::kit`), so the words mean
//! the same in Bravo's editor, in a program's own window and in `tools/bravotest`. The one
//! word that isn't done here is `draw`: only whoever runs the program has something to draw
//! on (`World::draws` and `Space::draws` say what there is to draw).
//!
//! To a program a thing is a `Thing`; here it's its number in the world.

use alloc::format;
use super::share::Counted;
use alloc::string::String;
use alloc::vec::Vec;

use super::run::{Items, Value};
use crate::game::space::Space;
use crate::game::{Camera, Form, Moves, World};

fn number(args: &[Value], k: usize) -> f64 {
    match args.get(k) {
        Some(Value::Number(n)) => *n,
        Some(Value::Whole(w)) => *w as f64,
        _ => 0.0,
    }
}

fn words(args: &[Value], k: usize) -> &str {
    match args.get(k) {
        Some(Value::Text(t)) => t.as_str(),
        _ => "",
    }
}

/// The thing a program handed over, as its number.
fn thing(args: &[Value], k: usize) -> u32 {
    match args.get(k) {
        Some(Value::Whole(w)) if *w > 0 && *w <= u32::MAX as i64 => *w as u32,
        _ => 0,
    }
}

fn a_thing(id: u32) -> Value {
    Value::Whole(id as i64)
}

fn list(ids: Vec<u32>) -> Value {
    Value::List(Counted::new(Items(ids.into_iter().map(a_thing).collect())))
}

fn text(words: String) -> Value {
    Value::Text(Counted::new(words))
}

/// One of the `game` sub-language's words (all but `draw`).
pub fn flat(w: &mut World, function: &str, args: &[Value]) -> Result<Value, String> {
    let t = thing(args, 0);
    let n = |k: usize| number(args, k);
    let done = |r: Result<(), String>| r.map(|_| Value::Nothing);
    match function {
        "block" => w.block(words(args, 0), n(1), n(2), n(3), n(4)).map(a_thing),
        "ball" => w.ball(words(args, 0), n(1), n(2), n(3)).map(a_thing),
        "fixed" => done(w.set_moves(t, Moves::Fixed)),
        "driven" => done(w.set_moves(t, Moves::Driven)),
        "upright" => done(w.set_upright(t, true)),
        "ghost" => done(w.set_ghost(t, true)),
        "paint" => {
            let colour = match args.get(1) {
                Some(Value::Colour(c)) => *c & 0xFF_FFFF,
                _ => 0,
            };
            done(w.look(t, |thing| thing.colour = colour))
        }
        "caption" => {
            let caption = String::from(words(args, 1));
            done(w.look(t, |thing| thing.caption = caption))
        }
        "layer" => {
            let layer = n(1).clamp(-1000.0, 1000.0) as i32;
            done(w.look(t, |thing| thing.layer = layer))
        }
        "hidden" => {
            let hidden = matches!(args.get(1), Some(Value::Truth(true)));
            done(w.look(t, |thing| thing.hidden = hidden))
        }
        "x_of" => w.at(t).map(|p| Value::Number(p[0])),
        "y_of" => w.at(t).map(|p| Value::Number(p[1])),
        "angle_of" => w.angle(t).map(Value::Number),
        "speed_x" => w.speed(t).map(|v| Value::Number(v[0])),
        "speed_y" => w.speed(t).map(|v| Value::Number(v[1])),
        "put" => done(w.put(t, n(1), n(2))),
        "turn" => done(w.turn(t, n(1))),
        "go" => done(w.go(t, n(1), n(2))),
        "push" => done(w.push(t, n(1), n(2))),
        "spin" => done(w.spin(t, n(1))),
        "bouncy" => done(w.set_bouncy(t, n(1))),
        "grip" => done(w.set_grip(t, n(1))),
        "heavy" => done(w.set_heavy(t, n(1))),
        "gravity" => {
            w.gravity(n(0), n(1));
            Ok(Value::Nothing)
        }
        "advance" => {
            w.advance();
            Ok(Value::Nothing)
        }
        "look_at" => {
            w.camera = Camera::At([n(0), n(1)]);
            Ok(Value::Nothing)
        }
        "follow" => w.thing(t).map(|_| ()).map(|_| {
            w.camera = Camera::Follows(t);
            Value::Nothing
        }),
        "touching" => w.touching(t, words(args, 1)).map(list),
        "touches" => w.touches(t, thing(args, 1)).map(Value::Truth),
        "on_ground" => w.on_ground(t).map(Value::Truth),
        "bump" => w.bump(t).map(Value::Number),
        "things" => Ok(list(w.things(words(args, 0)))),
        "thing_at" => Ok(w.thing_at(n(0), n(1)).map_or(Value::Nothing, a_thing)),
        "kind_of" => w.thing(t).map(|thing| text(thing.kind.clone())),
        "there" => Ok(Value::Truth(w.there(t))),
        "take_away" => done(w.take_away(t)),
        "hinge" => done(w.hinge(t, thing(args, 1), n(2), n(3))),
        "pin" => done(w.pin(t, n(1), n(2))),
        "rod" => done(w.rod(t, thing(args, 1))),
        "rope" => done(w.rope(t, thing(args, 1), n(2))),
        "hang" => done(w.hang(t, n(1), n(2), None)),
        "let_go" => done(w.let_go(t)),
        "colour_of" => w.thing(t).map(|thing| Value::Colour(thing.colour)),
        "caption_of" => w.thing(t).map(|thing| text(thing.caption.clone())),
        "wide_of" | "tall_of" => w.thing(t).map(|thing| {
            Value::Number(match thing.form {
                Form::Block { wide, tall } | Form::Solid { wide, tall, .. } => if function == "wide_of" { wide } else { tall },
                Form::Ball { radius } => radius * 2.0,
            })
        }),
        "scene" => Ok(text(w.to_words())),
        "load_scene" => done(w.load(words(args, 0))),
        // What a studio needs besides: a thing made another size or kind, set free again,
        // everything about how it behaves read back, a picture on it, and every thing
        // there is.
        "resize" => done(w.resize(t, n(1), n(2))),
        "rename" => done(w.rename(t, words(args, 1))),
        "freed" => done(w.set_moves(t, Moves::Free)),
        "keep_upright" => done(w.set_upright(t, matches!(args.get(1), Some(Value::Truth(true))))),
        "pass_through" => done(w.set_ghost(t, matches!(args.get(1), Some(Value::Truth(true))))),
        "moves_of" => w.thing(t).map(|thing| {
            text(String::from(match thing.moves {
                Moves::Free => "free",
                Moves::Fixed => "fixed",
                Moves::Driven => "driven",
            }))
        }),
        "shape_of" => w.thing(t).map(|thing| text(String::from(if matches!(thing.form, Form::Ball { .. }) { "ball" } else { "block" }))),
        "is_upright" => w.thing(t).map(|thing| Value::Truth(thing.upright)),
        "is_ghost" => w.thing(t).map(|thing| Value::Truth(thing.ghost)),
        "is_hidden" => w.thing(t).map(|thing| Value::Truth(thing.hidden)),
        "bouncy_of" => w.bouncy(t).map(Value::Number),
        "grip_of" => w.grip(t).map(Value::Number),
        "heavy_of" => w.thing(t).map(|thing| Value::Number(thing.heavy)),
        "layer_of" => w.thing(t).map(|thing| Value::Whole(thing.layer as i64)),
        "picture_for" => {
            let file = String::from(words(args, 1));
            done(w.look(t, |thing| thing.picture = file))
        }
        "picture_of" => w.thing(t).map(|thing| text(thing.picture.clone())),
        "everything" => Ok(list(w.all().iter().map(|thing| thing.id).collect())),
        _ => Err(format!("Bravo itself went wrong here (`game` has no `{}`)", function)),
    }
}

/// One of the `game3d` sub-language's words (all but `draw`).
pub fn space(w: &mut Space, function: &str, args: &[Value]) -> Result<Value, String> {
    let t = thing(args, 0);
    let n = |k: usize| number(args, k);
    let three = |k: usize| [number(args, k), number(args, k + 1), number(args, k + 2)];
    let done = |r: Result<(), String>| r.map(|_| Value::Nothing);
    match function {
        "block" => w.block(words(args, 0), three(1), n(4), n(5), n(6)).map(a_thing),
        "ball" => w.ball(words(args, 0), three(1), n(4)).map(a_thing),
        "fixed" => done(w.set_moves(t, Moves::Fixed)),
        "driven" => done(w.set_moves(t, Moves::Driven)),
        "upright" => done(w.set_upright(t, true)),
        "ghost" => done(w.set_ghost(t, true)),
        "paint" => {
            let colour = match args.get(1) {
                Some(Value::Colour(c)) => *c & 0xFF_FFFF,
                _ => 0,
            };
            done(w.look(t, |thing| thing.colour = colour))
        }
        "hidden" => {
            let hidden = matches!(args.get(1), Some(Value::Truth(true)));
            done(w.look(t, |thing| thing.hidden = hidden))
        }
        "x_of" => w.at_of(t).map(|p| Value::Number(p[0])),
        "y_of" => w.at_of(t).map(|p| Value::Number(p[1])),
        "z_of" => w.at_of(t).map(|p| Value::Number(p[2])),
        "angle_of" => w.angle(t).map(Value::Number),
        "speed_x" => w.speed(t).map(|v| Value::Number(v[0])),
        "speed_y" => w.speed(t).map(|v| Value::Number(v[1])),
        "speed_z" => w.speed(t).map(|v| Value::Number(v[2])),
        "put" => done(w.put(t, three(1))),
        "turn" => done(w.turn(t, n(1))),
        "go" => done(w.go(t, three(1))),
        "push" => done(w.push(t, three(1))),
        "spin" => done(w.spin(t, n(1))),
        "bouncy" => done(w.set_bouncy(t, n(1))),
        "grip" => done(w.set_grip(t, n(1))),
        "heavy" => done(w.set_heavy(t, n(1))),
        "gravity" => {
            w.gravity(three(0));
            Ok(Value::Nothing)
        }
        "advance" => {
            w.advance();
            Ok(Value::Nothing)
        }
        "eye" => {
            w.eye = three(0).map(|v| if v.is_finite() { v.clamp(-1.0e6, 1.0e6) } else { 0.0 });
            Ok(Value::Nothing)
        }
        "look_at" => {
            w.at = three(0).map(|v| if v.is_finite() { v.clamp(-1.0e6, 1.0e6) } else { 0.0 });
            w.follows = None;
            Ok(Value::Nothing)
        }
        "follow" => w.thing(t).map(|_| ()).map(|_| {
            w.follows = Some(t);
            Value::Nothing
        }),
        "touching" => w.touching(t, words(args, 1)).map(list),
        "touches" => w.touches(t, thing(args, 1)).map(Value::Truth),
        "on_ground" => w.on_ground(t).map(Value::Truth),
        "bump" => w.bump(t).map(Value::Number),
        "things" => Ok(list(w.things(words(args, 0)))),
        "kind_of" => w.thing(t).map(|thing| text(thing.kind.clone())),
        "there" => Ok(Value::Truth(w.there(t))),
        "take_away" => done(w.take_away(t)),
        "scene" => Ok(text(w.to_words())),
        "load_scene" => done(w.load(words(args, 0))),
        _ => Err(format!("Bravo itself went wrong here (`game3d` has no `{}`)", function)),
    }
}
