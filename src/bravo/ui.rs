//! What an app's window holds, and what the person does to it.
//!
//! An app's window is described in terms of its state (`window ... end`), and the
//! description is run again whenever the state may have changed: each time it makes the
//! things on the screen afresh, as a list of these. Whoever runs the program shows them
//! (`Host::window`) and answers with the next thing the person does; Bravo then does what
//! that calls for (what the button `does`, the state's text or truth set) and describes the
//! window again.

use super::share::Counted;
use alloc::string::String;
use alloc::vec::Vec;

/// Something on the screen. Those that can be pressed, typed on or ticked have a number,
/// which says which one an `Event` is about.
#[derive(Clone, Debug, PartialEq)]
pub enum Widget {
    /// What's inside, one under another.
    Column(Vec<Widget>),
    /// What's inside, side by side.
    Row(Vec<Widget>),
    Label(Counted<String>),
    Button(Counted<String>, u32),
    /// A line to type on: the words beside it, and what's on it now.
    Field(Counted<String>, Counted<String>, u32),
    /// A box to tick: the words beside it, and whether it's ticked.
    Tick(Counted<String>, bool, u32),
    /// A little room.
    Space,
    /// A list of words to pick one of: the words, which is picked now (counted from 1; 0:
    /// none), and its number.
    Pick(Vec<Counted<String>>, i64, u32),
    /// Nothing to see: something to be done every so many seconds (its number says which).
    Every(f64, u32),
    /// A picture the program drew: how wide and tall, which of the pictures whoever runs
    /// the program was handed for this description (`Host::canvas`), and the number to
    /// answer with when it's pressed, if the program wants to know.
    Canvas(u32, u32, u32, Option<u32>),
    /// A window over the window: its title, and what's in it. While there is one, only
    /// what's in it can be used.
    Dialog(Counted<String>, Vec<Widget>),
    /// A menu: its name, and its items (each as a button is: its words and its number).
    Menu(Counted<String>, Vec<Widget>),
}

/// What the person did.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Pressed(u32),
    /// What's on a field now.
    Typed(u32, String),
    Ticked(u32, bool),
    /// Which of a list's words was picked (counted from 1).
    Picked(u32, i64),
    /// A canvas pressed: where, across and down, in its own dots.
    PressedAt(u32, f64, f64),
    /// The time has come round for something done by the clock.
    Tick(u32),
    /// The window was closed: the app is over.
    Closed,
}
