//! Reading aloud: English text to speech, all inside Theos (no internet, no voice files).
//! `text` asks the kernel's part in Bravo (`parts/speaking.bravo`) to turn writing into
//! sentences of sounds (by the 1976 Navy letter-to-sound rules, a list of the words they get
//! wrong, and a pronouncing dictionary for a natural voice); `synth` and `vits` make the sound.

pub mod vits;
pub mod synth;
pub mod text;

pub use synth::Voice;
#[allow(unused_imports)]
pub use text::Sentence;
