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
    /// Somewhere to type: the words beside it, what's on it now, its number, and how many
    /// lines tall it is (1: a line, where Enter presses the button after it; more: a box
    /// of so many lines, where Enter starts a new line).
    Field(Counted<String>, Counted<String>, u32, u32),
    /// A knob on a line, to slide between two numbers: the words beside it, the least and
    /// the most, where it is now, whether it stops only at whole numbers, and its number.
    Slider(Counted<String>, f64, f64, f64, bool, u32),
    /// A box to tick: the words beside it, and whether it's ticked.
    Tick(Counted<String>, bool, u32),
    /// A little room.
    Space,
    /// A list of words to pick one of: the words, which is picked now (counted from 1; 0:
    /// none), and its number.
    Pick(Vec<Counted<String>>, i64, u32),
    /// Nothing to see: something to be done every so many seconds (its number says which).
    Every(f64, u32),
    /// Nothing to see: the keys pressed in the window are the app's to hear of (its
    /// number says what's done), unless something to type on has them.
    Keys(u32),
    /// Nothing to see: the app is to be told when Theos opens it at one of its things (a
    /// note or a person the Applications menu's search found), with `Event::Opened`.
    Opened(u32),
    /// Nothing to see: the app is to be told when its window is being closed, with
    /// `Event::Closing`, and given the turns to do what that does before it ends.
    Closing(u32),
    /// A picture the program drew: how wide and tall, which of the pictures whoever runs
    /// the program was handed for this description (`Host::canvas`), and what the program
    /// wants to know of the pointer on it.
    Canvas(u32, u32, u32, Held),
    /// A window over the window: its title, and what's in it. While there is one, only
    /// what's in it can be used.
    Dialog(Counted<String>, Vec<Widget>),
    /// A menu: its name, and its items (each as a button is: its words and its number).
    Menu(Counted<String>, Vec<Widget>),
    /// Another window of the app's, beside its first: its title, the size it asks for,
    /// what's in it, the number to answer with when the person closes it, and which of
    /// the app's other windows it is (the first written is 1: the same from one
    /// description to the next, whatever its title says now).
    Window(Counted<String>, (u32, u32), Vec<Widget>, u32, u32),
}

/// What a canvas's program wants to know of the pointer: the number to answer with when
/// it's pressed, when the pointer moves with the button still down, and when the button is
/// let go (each only if the program says what it does then).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Held {
    pub pressed: Option<u32>,
    pub dragged: Option<u32>,
    pub released: Option<u32>,
    /// (And the wheel turned over it.)
    pub scrolled: Option<u32>,
    /// (And: it's a canvas that fills its window. It was drawn as big as the room
    /// whoever runs the program said there was; when there's more or less, that's said
    /// with `Event::Sized`, and the description draws it again.)
    pub fills: bool,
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
    /// A canvas pressed: where, across and down, in its own dots. (And the pointer moved
    /// on with the button down, and the button let go: the same number says which of the
    /// three it is, since each has its own, `Held`'s.)
    PressedAt(u32, f64, f64),
    /// Where a slider's knob was put.
    Slid(u32, f64),
    /// One of the app's other windows was closed by the person.
    Shut(u32),
    /// The time has come round for something done by the clock.
    Tick(u32),
    /// The wheel turned over a canvas: where the pointer is, in its own dots, and how
    /// many steps (more than none: down the page).
    Scrolled(u32, f64, f64, i64),
    /// Theos opened the app at one of its things: which (its place in the app's list,
    /// from 1).
    Opened(u32, i64),
    /// The window is being closed: what that does is done (then it's closed, `Closed`).
    Closing(u32),
    /// A key was pressed: the letter it types, or its name ("enter", "backspace",
    /// "delete", "esc", "tab", "left", "right", "up", "down", "home", "end").
    Key(u32, String),
    /// The room in the window has changed: nothing to do but describe it again (a canvas
    /// that fills it is drawn as big as there's room for now).
    Sized,
    /// Nothing was done: a moment has passed since the person last did something, and
    /// what the app remembers is to be kept now (only from a host that keeps apps' states,
    /// `Host::keeps_state`, after it was told the state `state_waits`).
    Settled,
    /// The window was closed: the app is over.
    Closed,
}
