//! The films' and songs' program in Bravo (`src/media/media.bravo`), carried ready made in the
//! code of whatever reads such files (the kernel, and each app that does: `partrun.rs`), and
//! how `src/media/told.rs` asks it.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::bravo::run::{self, Limits};
pub use crate::bravo::run::{Host, Value};
use crate::partrun::{part, twice, with};

part!(MEDIA, "media", theos_part_media, theos_part_media_end);

/// The part itself (the kernel puts one built on this computer in its place).
#[allow(dead_code)]
pub fn part() -> &'static crate::partrun::Part {
    &MEDIA
}

/// One of its functions asked, with a host that answers its words (the file's bytes): what it
/// gives or why it stopped, and what the first value it was handed holds after (an open file,
/// which it changes), both the asker's alone.
pub fn run(function: &str, args: Vec<Value>, host: &mut dyn Host) -> (Result<Value, String>, Option<Value>) {
    twice(&MEDIA, args, &mut |args| once(function, args, host))
}

fn once(function: &str, args: Vec<Value>, host: &mut dyn Host) -> (Result<Value, String>, Option<Value>) {
    with(&MEDIA, |code, kept| {
        let (mut said, changed) = run::call_changing(code, function, args, host, Limits { share: false, ..Limits::default() }, kept);
        let owned = said.as_mut().map_or(true, |v| v.own(0));
        let first = changed.into_iter().next().and_then(|mut v| v.own(0).then_some(v));
        let said = said.map_err(|s| {
            crate::partrun::stopped(&MEDIA, &s.message);
            format!("{} stopped at line {}: {}", function, s.line, s.message)
        });
        (if owned { said } else { Err(format!("{} gave back something too deep", function)) }, first)
    })
    .unwrap_or_else(|| (Err(String::from("the films' program couldn't be read back")), None))
}
