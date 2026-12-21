//! The local network's words as Theos's kernel had them in Rust (`src/lan.rs`, until 20
//! December 2026), kept here to hold the Bravo part (`src/parts/network.bravo`) against:
//! what a network card is called, and "WiFi.txt".

/// A card's PCI numbers (as `pci::Device` has them).
pub struct Device {
    pub vendor: u16,
    pub device: u16,
    pub subclass: u8,
}

/// What a network card is called, from its PCI numbers: (name, wireless).
pub fn card_name(d: &Device) -> (String, bool) {
    let wifi = d.subclass == 0x80 || matches!(d.vendor, 0x168C | 0x14C3 | 0x1814);
    let maker = match d.vendor {
        0x8086 => "Intel",
        0x10EC => "Realtek",
        0x14E4 => "Broadcom",
        0x168C | 0x1969 | 0x17CB => "Qualcomm Atheros",
        0x14C3 => "MediaTek",
        0x1814 => "Ralink",
        0x11AB | 0x1B4B => "Marvell",
        0x1AF4 => "QEMU",
        _ => "",
    };
    let model = match (d.vendor, d.device, wifi) {
        (0x8086, 0x0082 | 0x0085, true) => " Centrino Advanced-N 6205",
        (0x8086, 0x422B | 0x4238, true) => " Centrino Ultimate-N 6300",
        (0x8086, 0x0087 | 0x0089, true) => " Centrino Advanced-N 6250",
        (0x8086, 0x008A | 0x008B, true) => " Centrino Wireless-N 1030",
        (0x8086, 0x0090 | 0x0091, true) => " Centrino Advanced-N 6230",
        (0x8086, 0x0887 | 0x0888, true) => " Centrino Wireless-N 2230",
        (0x8086, 0x0890 | 0x0891, true) => " Centrino Wireless-N 2200",
        (0x8086, 0x4232 | 0x4237, true) => " WiFi Link 5100",
        (0x8086, 0x4235 | 0x4236, true) => " Ultimate N WiFi Link 5300",
        (0x8086, 0x08B1 | 0x08B2, true) => " Wireless-AC 7260",
        (0x8086, 0x08B3 | 0x08B4, true) => " Wireless-AC 3160",
        (0x8086, 0x095A | 0x095B, true) => " Wireless-AC 7265",
        (0x8086, 0x3165 | 0x3166, true) => " Wireless-AC 3165",
        (0x8086, 0x24F3 | 0x24F4, true) => " Wireless-AC 8260",
        (0x8086, 0x24FD, true) => " Wireless-AC 8265",
        (0x8086, 0x2526, true) => " Wireless-AC 9260",
        (0x8086, 0x2723, true) => " Wi-Fi 6 AX200",
        (0x8086, 0x2725, true) => " Wi-Fi 6E AX210",
        (0x10EC, 0x8168 | 0x8161, false) => " RTL8111/8168",
        (0x10EC, 0x8169 | 0x8167, false) => " RTL8169",
        (0x10EC, 0x8136, false) => " RTL810x",
        (0x10EC, 0x8125 | 0x3000, false) => " RTL8125 (2.5 Gbit)",
        _ => "",
    };
    let what = if wifi { "Wi-Fi" } else { "network card" };
    (format!("{}{} {} ({:04x}:{:04x})", maker, model, what, d.vendor, d.device).trim().into(), wifi)
}

/// `Net::load_saved`'s list.
pub fn load_saved(text: &str) -> Vec<(Vec<u8>, [u8; 32])> {
    let mut saved = Vec::new();
        let hex = |s: &str| -> Option<Vec<u8>> { (s.len() % 2 == 0).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect::<Option<Vec<u8>>>()).flatten() };
        for line in text.lines() {
            let mut it = line.split_whitespace();
            let (Some(name), Some(key)) = (it.next().and_then(hex), it.next().and_then(hex)) else { continue };
            if key.len() == 32 && !name.is_empty() && name.len() <= 32 {
                let mut k = [0u8; 32];
                k.copy_from_slice(&key);
                saved.push((name, k));
            }
        }
    saved
}

/// `Net::saved_text`.
pub fn saved_text(saved: &[(Vec<u8>, [u8; 32])]) -> String {
    let hex = |b: &[u8]| b.iter().map(|x| format!("{:02x}", x)).collect::<String>();
    saved.iter().map(|(n, k)| format!("{} {}\n", hex(n), hex(k))).collect()
}
