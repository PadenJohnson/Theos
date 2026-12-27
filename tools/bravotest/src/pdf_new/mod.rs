//! The PDF reader's way round a file, and its saving, as they are now: `src/pdf/file.rs` and
//! `edit.rs` round the program in Bravo `src/pdf/pdf.bravo`, and `func.rs` and `type1.rs`,
//! which keep a colour function and a Type 1 font as the program made them.

#[path = "../../../../src/pdf/edit.rs"]
pub mod edit;
#[path = "../../../../src/pdf/file.rs"]
pub mod file;
#[path = "../../../../src/pdf/func.rs"]
pub mod func;
#[path = "../../../../src/pdf/obj.rs"]
pub mod obj;
#[path = "../../../../src/pdf/type1.rs"]
pub mod type1;
/// (Only the names Adobe's standard table gives the codes, which a Type 1 font is handed.)
pub mod fonts {
    pub use crate::reference::pdf::fontnames::std_glyph_name;
}
/// (Only the packing, which a photo's dots go through.)
pub mod write {
    pub fn zlib(data: &[u8]) -> Vec<u8> {
        bravotest::flate::deflate_zlib(data)
    }
}
