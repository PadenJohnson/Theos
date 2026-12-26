//! `crate::mediapart` for a tool: the films' and songs' program in Bravo read from its source
//! (`src/media/media.bravo`), as `host_parts` reads a part.

pub use bravotest::bravo::run::{Host, Value};

pub fn run(function: &str, args: Vec<Value>, host: &mut dyn Host) -> (Result<Value, String>, Option<Value>) {
    crate::host_parts::change_with("media", function, args, host)
}
