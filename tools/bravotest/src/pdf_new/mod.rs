//! The PDF reader's way round a file, and its saving, as they are now: `src/pdf/file.rs` and
//! `edit.rs` round the program in Bravo `src/pdf/pdf.bravo`.

#[path = "../../../../src/pdf/edit.rs"]
pub mod edit;
#[path = "../../../../src/pdf/file.rs"]
pub mod file;
#[path = "../../../../src/pdf/filter.rs"]
pub mod filter;
#[path = "../../../../src/pdf/obj.rs"]
pub mod obj;
/// (Only the packing, which a photo's dots go through.)
pub mod write {
    pub fn zlib(data: &[u8]) -> Vec<u8> {
        bravotest::flate::deflate_zlib(data)
    }
}
