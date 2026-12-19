//! Which commit this kernel was built from, and that commit's time (set by build.rs). Kept in
//! this one small file and read through functions that aren't inlined: every commit changes
//! it, and only this file then has to be compiled again for that, not the big files that show
//! it (the desktop's log viewer, the crash screen).

/// Marks this file as a Theos kernel, with its build and commit time (seconds since 1970),
/// so an update on a USB drive can be recognised and compared (`update::kernel_build`).
#[used]
pub static KERNEL_MARK: &str = concat!("THEOS-KERNEL:", env!("THEOS_BUILD"), ":", env!("THEOS_BUILD_TIME"), ";");

/// The same under the name from before Theos was renamed (2026-12-11). A Theos set up on a
/// computer's disk before 16 December 2026 looks for this one in an update, and wouldn't
/// know a kernel without it; a kernel from that day on looks for either. It can go once no
/// computer still runs a kernel older than that (each takes the first update it's offered,
/// and knows both from then on).
#[used]
pub static KERNEL_MARK_OLD: &str = concat!("SOLON-KERNEL:", env!("THEOS_BUILD"), ":", env!("THEOS_BUILD_TIME"), ";");

/// The version and build number, for an update on a USB drive to say which it is
/// (`update::kernel_build`; kernels before 0.9 have none).
#[used]
pub static VERSION_MARK: &str = concat!("THEOS-VERSION:", env!("THEOS_VERSION"), ":", env!("THEOS_BUILD_NUMBER"), ";");

/// Theos's version: the last checkpoint's (VERSION), e.g. "0.9".
#[inline(never)]
pub fn version() -> &'static str {
    env!("THEOS_VERSION")
}

/// The build's number: how many commits there are up to this one.
#[inline(never)]
pub fn build_number() -> u32 {
    env!("THEOS_BUILD_NUMBER").parse().unwrap_or(0)
}

/// "Theos 0.9, build 1342 (d7d038c)".
pub fn named() -> alloc::string::String {
    alloc::format!("Theos {}, build {} ({})", version(), build_number(), build())
}

/// The commit, e.g. "a93a5c0" ("+" after it: built with changes not yet committed).
#[inline(never)]
pub fn build() -> &'static str {
    env!("THEOS_BUILD")
}

/// The commit's time, in seconds since 1970.
#[inline(never)]
pub fn build_time() -> u64 {
    env!("THEOS_BUILD_TIME").parse().unwrap_or(0)
}
