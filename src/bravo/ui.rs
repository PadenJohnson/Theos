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
}

/// What the person did.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Pressed(u32),
    /// What's on a field now.
    Typed(u32, String),
    Ticked(u32, bool),
    /// The window was closed: the app is over.
    Closed,
}
