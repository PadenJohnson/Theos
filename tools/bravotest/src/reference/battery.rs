//! Theos's battery figures as its kernel worked them out in Rust (`src/battery.rs`, until 20
//! December 2026), kept here to hold the Bravo part (`src/parts/battery.bravo`) against: what
//! the firmware's battery packages say, and the charge, time left and health from that. (The
//! firmware's own code that gives the packages stays Rust.) A package's elements come as
//! numbers or words, as `int` and `text` make them of the firmware's values.

#[derive(Clone, Debug)]
pub struct Element {
    pub number: Option<u64>,
    pub words: String,
}

/// What a battery is (changes rarely: read again now and then).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    /// Capacities in mWh (otherwise mAh, and rates in mA).
    pub mwh: bool,
    pub design: Option<u32>,
    /// What it holds when full now (less than `design` as it ages).
    pub full: Option<u32>,
    /// Design voltage, mV.
    pub voltage: Option<u32>,
    pub cycles: Option<u32>,
    pub model: String,
    pub serial: String,
    pub chemistry: String,
    pub maker: String,
}

/// One battery bay and what's in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Battery {
    /// Where it is in the firmware's namespace (\_SB.BAT0).
    pub name: String,
    pub present: bool,
    pub info: Option<Info>,
    pub charging: bool,
    pub discharging: bool,
    pub critical: bool,
    pub remaining: Option<u32>,
    pub rate: Option<u32>,
    /// The rate smoothed over a couple of minutes (`Power::smooth`), what "time left" goes by.
    pub avg_rate: Option<u32>,
    /// mV
    pub voltage: Option<u32>,
}

impl Battery {
    fn full(&self) -> Option<u32> {
        let i = self.info.as_ref()?;
        i.full.filter(|&f| f > 0).or(i.design.filter(|&d| d > 0))
    }

    /// Charge, 0-100.
    pub fn percent(&self) -> Option<u8> {
        let (r, f) = (self.remaining?, self.full()?);
        Some(((r as u64 * 100 + f as u64 / 2) / f as u64).min(100) as u8)
    }

    /// Minutes until empty (discharging) or full (charging), if the battery says how fast.
    pub fn minutes(&self) -> Option<u32> {
        let rate = self.avg_rate.or(self.rate).filter(|&r| r > 0)?;
        let r = self.remaining?;
        let left = if self.discharging {
            r
        } else if self.charging {
            self.full()?.saturating_sub(r)
        } else {
            return None;
        };
        let m = left as u64 * 60 / rate as u64;
        (m < 100 * 60).then_some(m as u32)
    }

    /// What it holds now against what it held new, 0-100.
    pub fn health(&self) -> Option<u8> {
        let i = self.info.as_ref()?;
        let (f, d) = (i.full.filter(|&f| f > 0)?, i.design.filter(|&d| d > 0)?);
        Some((f as u64 * 100 / d as u64).min(100) as u8)
    }
}

/// Everything at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Power {
    pub batteries: Vec<Battery>,
    /// Plugged in (None if the firmware doesn't say).
    pub on_ac: Option<bool>,
}

impl Power {
    fn present(&self) -> impl Iterator<Item = &Battery> {
        self.batteries.iter().filter(|b| b.present)
    }

    pub fn has_battery(&self) -> bool {
        self.present().next().is_some()
    }

    /// Charge of all batteries together, 0-100.
    pub fn percent(&self) -> Option<u8> {
        let (mut r, mut f) = (0u64, 0u64);
        for b in self.present() {
            r += b.remaining? as u64;
            f += b.full()? as u64;
        }
        if f == 0 {
            return None;
        }
        Some(((r * 100 + f / 2) / f).min(100) as u8)
    }

    pub fn charging(&self) -> bool {
        self.present().any(|b| b.charging)
    }

    /// Running on the battery: unplugged, or a battery says it's emptying.
    pub fn on_battery(&self) -> bool {
        self.has_battery() && (self.on_ac == Some(false) || (self.on_ac.is_none() && self.present().any(|b| b.discharging)))
    }

    /// Smooth the batteries' rates, from the reading `dt` seconds before (`prev`): each rate
    /// averaged over about two minutes (`math::smooth::blend`), so a minute of hard work or of
    /// idling doesn't swing "time left" by hours. Starting to charge or to drain starts over.
    pub fn smooth(&mut self, prev: &Power, dt: f64) {
        for b in self.batteries.iter_mut() {
            let Some(rate) = b.rate.filter(|&r| r > 0) else { continue };
            let old = prev.batteries.iter().find(|o| o.name == b.name && o.charging == b.charging && o.discharging == b.discharging).and_then(|o| o.avg_rate.or(o.rate)).filter(|&r| r > 0);
            b.avg_rate = Some(match old {
                Some(o) => { let _ = (o, dt); rate }
                None => rate,
            });
        }
    }

    pub fn minutes(&self) -> Option<u32> {
        let mut total = 0;
        let mut any = false;
        for b in self.present().filter(|b| b.charging || b.discharging) {
            total += b.minutes()?;
            any = true;
        }
        any.then_some(total)
    }
}


fn value(p: &[Element], at: usize) -> Option<u32> {
    let v = p.get(at)?.number? as u32;
    (v != 0xFFFF_FFFF).then_some(v)
}

fn text(e: &Element) -> String {
    e.words.clone()
}

/// What `_BIX` (`bix`) or `_BIF` says (`read_info`, the package's length checked before).
pub fn info(bix: bool, p: &[Element]) -> Info {
    if bix {
        Info {
            mwh: value(p, 1) == Some(0),
            design: value(p, 2),
            full: value(p, 3),
            voltage: value(p, 5),
            cycles: value(p, 8).filter(|&c| c > 0),
            model: text(&p[16]),
            serial: text(&p[17]),
            chemistry: text(&p[18]),
            maker: text(&p[19]),
        }
    } else {
        Info {
            mwh: value(p, 0) == Some(0),
            design: value(p, 1),
            full: value(p, 2),
            voltage: value(p, 4),
            cycles: None,
            model: text(&p[9]),
            serial: text(&p[10]),
            chemistry: text(&p[11]),
            maker: text(&p[12]),
        }
    }
}

/// What `_BST` says, into a battery (`read_battery`).
pub fn state(b: &mut Battery, p: &[Element]) {
    let state = value(p, 0).unwrap_or(0);
    b.discharging = state & 1 != 0;
    b.charging = state & 2 != 0 && !b.discharging;
    b.critical = state & 4 != 0;
    b.rate = value(p, 1).map(|r| if r & 0x8000_0000 != 0 { r.wrapping_neg() } else { r }).filter(|&r| r < 0x8000_0000);
    b.remaining = value(p, 2);
    b.voltage = value(p, 3);
}
