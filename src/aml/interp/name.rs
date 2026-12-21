//! Names in the firmware's namespace (`\_SB_.PCI0.LPCB.EC0_`), as text. (How AML writes them
//! is read by the kernel's part in Bravo, `parts/acpi.bravo`.)

use alloc::string::String;
use alloc::vec::Vec;

use super::Error;

/// A name segment: four characters, padded with `_`.
pub type Seg = [u8; 4];

/// A place in the namespace, from the root: its segments.
pub type Path = Vec<Seg>;

/// A name as written: from the root (`\`), or relative to a scope, after `up` steps up (`^`).
/// A relative name of one segment and no `^` is searched for up the scopes when used.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Name {
    pub root: bool,
    pub up: u8,
    pub segs: Path,
}

fn seg_of(s: &str) -> Result<Seg, Error> {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 4 || !b.iter().all(|&c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_') {
        return Err(Error::BadName);
    }
    let mut seg = [b'_'; 4];
    seg[..b.len()].copy_from_slice(b);
    Ok(seg)
}

impl Name {
    pub fn root() -> Name {
        Name { root: true, up: 0, segs: Vec::new() }
    }

    /// From text: `\_SB.PCI0`, `^_DOS`, `_BCL`, `\` (segments of fewer than four characters
    /// are padded).
    pub fn from_str(s: &str) -> Result<Name, Error> {
        let mut n = Name::default();
        let mut rest = s;
        if let Some(r) = rest.strip_prefix('\\') {
            n.root = true;
            rest = r;
        } else {
            while let Some(r) = rest.strip_prefix('^') {
                n.up += 1;
                rest = r;
            }
        }
        if !rest.is_empty() {
            for part in rest.split('.') {
                n.segs.push(seg_of(part)?);
            }
        }
        Ok(n)
    }

    /// Where it is from `scope` (no search): a path from the root.
    pub fn resolve(&self, scope: &Name) -> Result<Name, Error> {
        if self.root {
            return Ok(self.clone());
        }
        let mut p = scope.segs.clone();
        for _ in 0..self.up {
            if p.pop().is_none() {
                return Err(Error::BadName);
            }
        }
        p.extend_from_slice(&self.segs);
        Ok(Name { root: true, up: 0, segs: p })
    }

    /// As the firmware's tools write it: `\_SB_.PCI0.BAT0`.
    pub fn as_string(&self) -> String {
        let mut s = String::new();
        if self.root {
            s.push('\\');
        }
        for _ in 0..self.up {
            s.push('^');
        }
        for (i, seg) in self.segs.iter().enumerate() {
            if i > 0 {
                s.push('.');
            }
            s.extend(seg.iter().map(|&c| c as char));
        }
        s
    }
}

impl core::fmt::Display for Name {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.write_str(&self.as_string())
    }
}
