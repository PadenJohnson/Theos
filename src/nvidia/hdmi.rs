//! HDMI's own packets, the parts that are only sums (free of the kernel: `tools/nvtest`
//! checks them): the picture's description packed as the display engine's registers take
//! it, and how many sound packets fit in a line's blanking.

/// The pixel times kept clear before the next line's picture (nouveau nv50_hdmi_enable).
pub const REKEY: u32 = 56;

/// How many sound packets fit in a line's blanking (nouveau nv50_hdmi_enable: the blanking
/// less the rekey and "18, a constant from tegra", in packets of 32 pixel times).
pub fn max_ac_packet(htotal: u32, hdisplay: u32) -> u32 {
    htotal.saturating_sub(hdisplay).saturating_sub(REKEY + 18) / 32
}

/// A packet of up to seventeen bytes (three of header, then the check sum and the rest) as
/// five registers take it: the header, then two runs of seven bytes, each as four low and
/// three high (nouveau pack_hdmi_infoframe).
pub fn pack(raw: &[u8]) -> [u32; 5] {
    let at = |k: usize| *raw.get(k).unwrap_or(&0) as u32;
    [
        at(0) | at(1) << 8 | at(2) << 16,
        at(3) | at(4) << 8 | at(5) << 16 | at(6) << 24,
        at(7) | at(8) << 8 | at(9) << 16,
        at(10) | at(11) << 8 | at(12) << 16 | at(13) << 24,
        at(14) | at(15) << 8 | at(16) << 16,
    ]
}
