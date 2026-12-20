//! Thermal zones as Theos's kernel made sense of them in Rust, and what it did about them
//! (`src/thermal.rs`, and `thermal_work` from `src/aml/mod.rs`, until 20 December 2026),
//! kept here to hold the Bravo part (`src/parts/thermal.bravo`) against. The firmware's code
//! isn't run here: a look takes the temperatures read (None for a zone left alone after
//! three failures, a failed read, or one that made no sense), and gives back the fans
//! switched and the lines logged instead of switching and logging.

#[derive(Clone, Debug, Default)]
pub struct Zone {
    /// (The original's was a `Name`, logged by its `Display`.)
    pub path: String,
    pub critical: Option<u32>,
    pub hot: Option<u32>,
    pub passive: Option<u32>,
    pub active: Vec<(u32, Vec<String>)>,
}

/// A temperature that makes sense: between -73 °C and 177 °C (some firmware gives 0 or ones
/// for "none").
pub fn sane(v: u64) -> Option<u32> {
    (2000..4500).contains(&v).then_some(v as u32)
}

/// Tenths of a kelvin as degrees Celsius, in tenths.
pub fn tenths_c(dk: u32) -> i32 {
    dk as i32 - 2732
}

/// "52.3 °C".
pub fn celsius_text(dk: u32) -> String {
    let t = tenths_c(dk);
    format!("{}{}.{} °C", if t < 0 { "-" } else { "" }, t.abs() / 10, t.abs() % 10)
}

/// One line for the log: each zone and its limits.
pub fn describe(zones: &[Zone], fans: usize) -> String {
    let mut s = format!("{} thermal zone(s)", zones.len());
    for z in zones {
        s.push_str(&format!("; {}", z.path));
        let mut lims = Vec::new();
        let mut add = |what: &str, v: Option<u32>| {
            if let Some(v) = v {
                lims.push(format!("{} {}", what, celsius_text(v)));
            }
        };
        add("critical", z.critical);
        add("hot", z.hot);
        add("passive", z.passive);
        for (t, f) in &z.active {
            lims.push(format!("fans ({}) at {}", f.len(), celsius_text(*t)));
        }
        if !lims.is_empty() {
            s.push_str(&format!(" ({})", lims.join(", ")));
        }
    }
    if fans > 0 {
        s.push_str(&format!("; {} fan(s)", fans));
    }
    s
}

/// What `thermal_work` kept in the machine between looks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pub fans_on: Vec<Vec<bool>>,
    pub over_critical: u32,
    pub was_hot: bool,
    pub passive: u32,
}

/// What a look did: the fans switched (zone, level, on), what `TOO_HOT` was set to (None: left
/// alone), the processor's hold passed on (None: unchanged), and the lines logged (but those
/// of failed switches).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Did {
    pub switched: Vec<(usize, usize, bool)>,
    pub too_hot: Option<u32>,
    pub cap: Option<u32>,
    pub lines: Vec<String>,
}

/// `thermal_work`, with each zone's temperature already read (`temps`) and `TOO_HOT` as it was.
pub fn look(zones: &[Zone], temps: &[Option<u32>], m: &mut Kept, too_hot_now: u32) -> Did {
    let mut did = Did::default();
    let (mut critical, mut hot, mut passive_over, mut passive_clear) = (false, false, false, true);
    for k in 0..zones.len() {
        let z = zones[k].clone();
        let Some(t) = temps[k] else { continue };
        critical |= z.critical.is_some_and(|c| t >= c);
        hot |= z.hot.is_some_and(|h| t >= h);
        if let Some(p) = z.passive {
            passive_over |= t >= p;
            // (Let go only once 2 °C below the limit.)
            passive_clear &= t + 20 < p;
        }
        // Active cooling: each level's fans on past its temperature, off again 2 °C below.
        for (lvl, (at, fans)) in z.active.iter().enumerate() {
            let was = m.fans_on[k][lvl];
            let want = if was { t + 20 >= *at } else { t >= *at };
            if want != was {
                did.switched.push((k, lvl, want));
                m.fans_on[k][lvl] = want;
                did.lines.push(format!("thermal: {} at {}: {} fan(s) {}", z.path, celsius_text(t), fans.len(), if want { "on" } else { "off" }));
            }
        }
    }
    // Critical twice in a row (ten seconds apart): turn off now, before the hardware does.
    m.over_critical = if critical { m.over_critical + 1 } else { 0 };
    if m.over_critical == 2 {
        did.lines.push(String::from("thermal: past the critical temperature twice in a row: turning off"));
        did.too_hot = Some(2);
    } else if hot && !m.was_hot && too_hot_now != 2 {
        did.lines.push(String::from("thermal: past the hot temperature: going to sleep"));
        did.too_hot = Some(1);
    }
    m.was_hot = hot;
    // Passive: the speed held down a step further each look while past the limit, and let
    // go a step at a time once below it.
    let before = m.passive;
    if passive_over {
        m.passive = (m.passive + 1).min(3);
    } else if passive_clear {
        m.passive = m.passive.saturating_sub(1);
    }
    if m.passive != before {
        did.lines.push(format!("thermal: {}", if m.passive > before { "past the passive limit: the processor held down further" } else { "below the passive limit: the processor let go a step" }));
        did.cap = Some(m.passive);
    }
    did
}
