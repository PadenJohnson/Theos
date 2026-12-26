//! The MP4 index reader both ways: the Rust as it was (`mp4read`, which the old packet reader
//! goes by), and what stands for it now (`mp4read_new`, `src/video/mp4read.rs`, asking the
//! program in Bravo).

#![allow(dead_code)]

#[path = "../reference/media/mp4read.rs"]
pub mod mp4read;
#[path = "../../../../src/video/mp4read.rs"]
pub mod mp4read_new;
