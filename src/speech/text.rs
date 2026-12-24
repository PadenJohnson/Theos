//! From written text to what's said: sentences (with the words as written, to show while
//! they're read), then each one's words as sounds with their stress, and in IPA for a
//! natural voice. All of it is worked out by the kernel's part `parts/speaking.bravo` (since
//! 24 December 2026); here it's asked: a text's sentences at once, and each one's sounds when
//! its turn comes, so a long text starts as soon as a short one.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::parts::{ask_values, Value};

/// One sound, as the synthesizer takes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Phone {
    /// Index into `synth::PHONES`.
    pub p: u8,
    /// The stressed vowel of a word.
    pub stress: bool,
    /// The first sound of a word.
    pub word_start: bool,
    /// Silence after it (milliseconds): commas, colons and the like.
    pub pause: u16,
}

pub struct Sentence {
    /// As written (shown on screen while it's read), and where it starts in the text given
    /// (bytes).
    pub text: String,
    pub start: usize,
    pub phones: Vec<Phone>,
    pub question: bool,
    /// For a natural voice: the sentence in IPA, with its punctuation (empty without a
    /// pronouncing dictionary).
    pub ipa: String,
    /// Its sounds have been worked out: without IPA, or with it.
    ready: Option<bool>,
}

impl Sentence {
    /// Its sounds worked out, if they aren't yet; with a pronouncing dictionary, in IPA too.
    pub fn sound(&mut self, lex: Option<&Lexicon>) {
        if self.ready.is_some_and(|with_ipa| with_ipa || lex.is_none()) {
            return;
        }
        self.ready = Some(lex.is_some());
        let dictionary = lex.map_or(Value::of_bytes(Vec::new()), |l| l.0.clone());
        let words = Value::Text(crate::bravo::share::Counted::new(self.text.clone()));
        let Some(s) = ask_values("speaking", "sounds_of", vec![words, dictionary]) else { return };
        // (A number for each: the sound, 256 stressed, 512 a word's first, 1024 times the
        // silence after it.)
        let n = |v: &Value| v.whole() as u32;
        self.phones = s.field(0).map_or(&[][..], Value::items).iter().map(n).map(|x| Phone { p: x as u8, stress: x & 256 != 0, word_start: x & 512 != 0, pause: (x >> 10) as u16 }).collect();
        self.question = s.field(1).is_some_and(Value::truth);
        self.ipa = String::from(s.field(2).map_or("", Value::text));
    }
}

/// Text into sentences, their sounds not worked out yet (`Sentence::sound`).
pub fn sentences(text: &str) -> Vec<Sentence> {
    let words = Value::Text(crate::bravo::share::Counted::new(String::from(text)));
    let Some(all) = ask_values("speaking", "sentences", vec![words]) else { return Vec::new() };
    all.items()
        .iter()
        .map(|s| Sentence { text: String::from(s.field(1).map_or("", Value::text)), start: s.field(0).map_or(0, |v| v.whole() as usize), phones: Vec::new(), question: false, ipa: String::new(), ready: None })
        .collect()
}

/// Text into sentences of sounds, ready to synthesize (with a pronouncing dictionary each in
/// IPA too): all at once, for the tools. (Those with nothing to say in them are left out.)
#[allow(dead_code)]
pub fn prepare_with(text: &str, lex: Option<&Lexicon>) -> Vec<Sentence> {
    let mut all = sentences(text);
    all.iter_mut().for_each(|s| s.sound(lex));
    all.retain(|s| !s.phones.is_empty());
    all
}

#[allow(dead_code)]
pub fn prepare(text: &str) -> Vec<Sentence> {
    prepare_with(text, None)
}

/// The pronouncing dictionary (`assets/speech/lexicon.tsv.xz`, 124,099 words: every word of
/// the CMU Pronouncing Dictionary's list, each as espeak-ng says it on its own; made by
/// `tools/speechtest/mklexicon.sh`): sorted "word<TAB>phonemes" lines, looked in by the part.
pub struct Lexicon(Value);

impl Lexicon {
    /// From the compressed dictionary (`decompress`: an xz decoder).
    pub fn new(xz: &[u8], decompress: fn(&[u8], usize) -> Option<Vec<u8>>) -> Option<Lexicon> {
        Some(Lexicon(Value::of_bytes(decompress(xz, xz.len() * 5)?)))
    }

    /// How many words it has.
    pub fn len(&self) -> usize {
        self.0.bytes().iter().filter(|&&b| b == b'\n').count()
    }
}
