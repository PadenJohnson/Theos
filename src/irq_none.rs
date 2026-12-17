//! The Raspberry Pi's devices are asked, as before: its PCI Express controller's interrupts
//! (MSI) aren't set up yet. The same calls as `irq.rs`, for the drivers both share.

/// A handle on one device's interrupt (never given out here).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line;

pub fn attach(_dev: &crate::pci::Device, _name: &str) -> Option<Line> {
    None
}

pub fn attach_msi(_dev: &crate::pci::Device, _name: &str) -> Option<Line> {
    None
}

pub fn prove(_line: Line, trigger: impl FnOnce()) -> bool {
    trigger();
    false
}

pub fn rung(_line: Option<Line>) -> bool {
    false
}

pub fn heard(_line: Option<Line>) -> bool {
    false
}

/// The devices whose interrupts are proven (none here).
pub fn proven() -> alloc::vec::Vec<(alloc::string::String, &'static str)> {
    alloc::vec::Vec::new()
}
