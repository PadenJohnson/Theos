//! The PDF reader's way round a file, and its saving, as they are now: `src/pdf/file.rs` and
//! `edit.rs` round the program in Bravo `src/pdf/pdf.bravo`, and `func.rs`, `type1.rs` and
//! `fonts.rs`, which keep a colour function, a Type 1 font and what a font's dictionary says
//! as the program made them.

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
#[path = "../../../../src/pdf/fonts.rs"]
pub mod fonts;
/// (Only the packing, which a photo's dots go through.)
pub mod write {
    pub fn zlib(data: &[u8]) -> Vec<u8> {
        bravotest::flate::deflate_zlib(data)
    }
}
