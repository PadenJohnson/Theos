//! Argon2id (RFC 9106): a key made from a passphrase, slowly and with a lot of memory on
//! purpose, so that trying a great many passphrases costs whoever tries a great deal.
//!
//! The memory is a table of 1,024-byte blocks, each made from the one before it and from
//! another chosen by what's in the table; going through it `passes` times is the work.
//! How much memory and how many passes are the person's computer's to say (`lock.rs`
//! measures and chooses); the answer for the same passphrase, salt and numbers is the same
//! on every computer.
//!
//! Checked against the RFC's example and another implementation.

use alloc::vec;
use alloc::vec::Vec;

use super::blake2::blake2b;

type Block = [u64; 128];

#[inline(always)]
fn blamka(x: u64, y: u64) -> u64 {
    x.wrapping_add(y).wrapping_add(2u64.wrapping_mul(x & 0xffff_ffff).wrapping_mul(y & 0xffff_ffff))
}

#[inline(always)]
fn mix(v: &mut Block, a: usize, b: usize, c: usize, d: usize) {
    v[a] = blamka(v[a], v[b]);
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = blamka(v[c], v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = blamka(v[a], v[b]);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = blamka(v[c], v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

/// One round over sixteen of a block's numbers (which sixteen: `at`).
#[inline(always)]
fn round(v: &mut Block, at: [usize; 16]) {
    mix(v, at[0], at[4], at[8], at[12]);
    mix(v, at[1], at[5], at[9], at[13]);
    mix(v, at[2], at[6], at[10], at[14]);
    mix(v, at[3], at[7], at[11], at[15]);
    mix(v, at[0], at[5], at[10], at[15]);
    mix(v, at[1], at[6], at[11], at[12]);
    mix(v, at[2], at[7], at[8], at[13]);
    mix(v, at[3], at[4], at[9], at[14]);
}

/// A block made from two: `into` is it (`over`: or what was there, with it).
fn press(x: &Block, y: &Block, into: &mut Block, over: bool) {
    let mut r = [0u64; 128];
    for k in 0..128 {
        r[k] = x[k] ^ y[k];
    }
    let mut z = r;
    for row in 0..8 {
        round(&mut z, core::array::from_fn(|k| 16 * row + k));
    }
    for col in 0..8 {
        round(&mut z, core::array::from_fn(|k| 2 * col + 16 * (k / 2) + k % 2));
    }
    for k in 0..128 {
        into[k] = if over { into[k] ^ z[k] ^ r[k] } else { z[k] ^ r[k] };
    }
}

/// A hash as long as is asked for (longer than BLAKE2b gives at once: made in pieces).
fn long_hash(out: &mut [u8], pieces: &[&[u8]]) {
    let len = (out.len() as u32).to_le_bytes();
    let mut all: Vec<&[u8]> = vec![&len[..]];
    all.extend_from_slice(pieces);
    if out.len() <= 64 {
        blake2b(out, &all);
        return;
    }
    let mut v = [0u8; 64];
    blake2b(&mut v, &all);
    let mut at = 0;
    out[..32].copy_from_slice(&v[..32]);
    at += 32;
    while out.len() - at > 64 {
        let before = v;
        blake2b(&mut v, &[&before]);
        out[at..at + 32].copy_from_slice(&v[..32]);
        at += 32;
    }
    let before = v;
    let rest = out.len() - at;
    blake2b(&mut out[at..at + rest], &[&before]);
}

/// How much work a key takes to make: memory in kibibytes, how many times through it, and
/// how many lanes it's laid out in (which is part of the answer, not of how it's worked
/// out: here they're done one after another).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cost {
    pub memory: u32,
    pub passes: u32,
    pub lanes: u32,
}

/// The most memory this will lay out (kibibytes): a wrong number in a file mustn't be
/// able to ask for all there is.
pub const MEMORY_MOST: u32 = 1024 * 1024;

/// The key for a passphrase and a salt (and, for the RFC's examples, a secret and other
/// data, usually none), `out` bytes of it. `None`: the numbers aren't ones Argon2 takes,
/// or there isn't the memory (`room` says, asked once for the bytes the table needs).
pub fn argon2id(out: &mut [u8], pass: &[u8], salt: &[u8], secret: &[u8], other: &[u8], cost: Cost, room: &mut dyn FnMut(usize) -> bool) -> Option<()> {
    let (p, t) = (cost.lanes, cost.passes);
    if p == 0 || p > 255 || t == 0 || out.len() < 4 || out.len() > 1024 || cost.memory < 8 * p || cost.memory > MEMORY_MOST || salt.len() < 8 {
        return None;
    }
    let blocks = (cost.memory / (4 * p)) * 4 * p;
    let lane = (blocks / p) as usize;
    let seg = lane / 4;
    if !room(blocks as usize * 1024) {
        return None;
    }
    // What everything starts from: all the numbers and all that was handed over.
    let le = |v: u32| v.to_le_bytes();
    let mut h0 = [0u8; 72];
    {
        let (pl, sl, kl, xl) = (le(pass.len() as u32), le(salt.len() as u32), le(secret.len() as u32), le(other.len() as u32));
        let (lp, lt, lm, li, lv, ly) = (le(p), le(out.len() as u32), le(cost.memory), le(t), le(0x13), le(2));
        blake2b(&mut h0[..64], &[&lp, &lt, &lm, &li, &lv, &ly, &pl, pass, &sl, salt, &kl, secret, &xl, other]);
    }
    let mut table: Vec<Block> = Vec::new();
    table.try_reserve_exact(blocks as usize).ok()?;
    table.resize(blocks as usize, [0u64; 128]);
    let words = |bytes: &[u8; 1024]| -> Block { core::array::from_fn(|k| u64::from_le_bytes(core::array::from_fn(|j| bytes[8 * k + j]))) };
    // Each lane's first two blocks.
    for l in 0..p {
        for first in 0..2u32 {
            h0[64..68].copy_from_slice(&le(first));
            h0[68..72].copy_from_slice(&le(l));
            let mut bytes = [0u8; 1024];
            long_hash(&mut bytes, &[&h0]);
            table[l as usize * lane + first as usize] = words(&bytes);
        }
    }
    let zero = [0u64; 128];
    for pass_no in 0..t {
        for slice in 0..4usize {
            for l in 0..p as usize {
                // The first half of the first pass chooses its blocks by where it is and
                // nothing else (so nothing about the passphrase shows in which memory is
                // touched then); the rest by what's in the table.
                let by_place = pass_no == 0 && slice < 2;
                let mut input = [0u64; 128];
                let mut addresses = [0u64; 128];
                if by_place {
                    input[0] = pass_no as u64;
                    input[1] = l as u64;
                    input[2] = slice as u64;
                    input[3] = blocks as u64;
                    input[4] = t as u64;
                    input[5] = 2;
                }
                let next_addresses = |input: &mut Block, addresses: &mut Block| {
                    input[6] += 1;
                    let mut once = [0u64; 128];
                    press(&zero, input, &mut once, false);
                    press(&zero, &once, addresses, false);
                };
                let from = if pass_no == 0 && slice == 0 { 2 } else { 0 };
                if by_place && from == 2 {
                    next_addresses(&mut input, &mut addresses);
                }
                for i in from..seg {
                    let j = slice * seg + i;
                    let prev = l * lane + if j == 0 { lane - 1 } else { j - 1 };
                    let chosen = if by_place {
                        if i % 128 == 0 {
                            next_addresses(&mut input, &mut addresses);
                        }
                        addresses[i % 128]
                    } else {
                        table[prev][0]
                    };
                    // Which lane, and which block of it: one already made, nearer ones
                    // more often.
                    let other_lane = if pass_no == 0 && slice == 0 { l } else { ((chosen >> 32) % p as u64) as usize };
                    let same = other_lane == l;
                    let area: u64 = if pass_no == 0 {
                        if slice == 0 {
                            i as u64 - 1
                        } else if same {
                            (slice * seg + i - 1) as u64
                        } else {
                            (slice * seg) as u64 - if i == 0 { 1 } else { 0 }
                        }
                    } else if same {
                        (lane - seg + i - 1) as u64
                    } else {
                        (lane - seg) as u64 - if i == 0 { 1 } else { 0 }
                    };
                    let low = chosen & 0xffff_ffff;
                    let x = (low * low) >> 32;
                    let back = area - 1 - ((area * x) >> 32);
                    let start = if pass_no == 0 || slice == 3 { 0 } else { (slice + 1) * seg };
                    let other = other_lane * lane + (start + back as usize) % lane;
                    let (a, b) = (table[prev], table[other]);
                    press(&a, &b, &mut table[l * lane + j], pass_no > 0);
                }
            }
        }
    }
    // The last block of every lane together, hashed to the key.
    let mut last = table[lane - 1];
    for l in 1..p as usize {
        for k in 0..128 {
            last[k] ^= table[l * lane + lane - 1][k];
        }
    }
    let mut bytes = [0u8; 1024];
    for k in 0..128 {
        bytes[8 * k..8 * k + 8].copy_from_slice(&last[k].to_le_bytes());
    }
    long_hash(out, &[&bytes]);
    // (Nothing of the table left lying.)
    for b in table.iter_mut() {
        *b = [0u64; 128];
    }
    bytes.iter_mut().for_each(|b| *b = 0);
    Some(())
}
