//! What the boot loader hands the kernel when it starts it: the screen, the memory there is,
//! the firmware's tables, the other cores, the words on the boot line, the files loaded
//! with the kernel.
//!
//! The kernel asks by leaving *requests* in its own file: each a mark the loader looks for
//! (four numbers), a revision, and a place for the address of the answer. The loader fills
//! the places in before the kernel's first instruction runs. This is Limine's boot protocol
//! (base revision 3, github.com/limine-bootloader/limine-protocol), which Theos's own
//! loader (`loader/src/proto.rs` is its side of this file) speaks too, so a Theos put on a
//! disk when Limine still started it goes on starting kernels that are newer.
//!
//! Until December 2026 this was the `limine` library. It's Theos's own now, with that
//! library's names where the kernel uses them, and only what Theos asks for: the requests
//! below, and the answers' fields Theos reads.
//!
//! Everything an answer points at is the loader's memory, which the kernel keeps for good
//! (`memory.rs` doesn't hand "bootloader reclaimable" memory out), so the answers are
//! `'static`.

use core::cell::UnsafeCell;
use core::ffi::{c_char, CStr};
use core::sync::atomic::{AtomicPtr, AtomicU64, Ordering};

/// The two numbers every request's mark starts with.
const COMMON: [u64; 2] = [0xc7b1dd30df4c8b88, 0x0a82e883a194f07b];

/// Which revision of the protocol the kernel was built for. The loader writes 0 in the
/// last number if it speaks that revision, and the revision it used in the second.
#[repr(C)]
pub struct BaseRevision {
    mark: u64,
    loaded: UnsafeCell<u64>,
    revision: UnsafeCell<u64>,
}

unsafe impl Sync for BaseRevision {}

impl BaseRevision {
    pub const fn new() -> BaseRevision {
        BaseRevision { mark: 0xf9562b2d5c95a6c8, loaded: UnsafeCell::new(0x6a7b384944536bdc), revision: UnsafeCell::new(3) }
    }

    /// Whether the loader speaks the kernel's revision.
    pub fn is_supported(&self) -> bool {
        unsafe { self.revision.get().read_volatile() == 0 }
    }
}

/// The marks before and after the requests (they're together in the file, in `.requests`,
/// so a loader needn't look through all of it).
#[repr(C)]
pub struct RequestsStartMarker([u64; 4]);
#[repr(C)]
pub struct RequestsEndMarker([u64; 2]);

impl RequestsStartMarker {
    pub const fn new() -> RequestsStartMarker {
        RequestsStartMarker([0xf6b8f4b39de7d1ae, 0xfab91a6940fcb9cf, 0x785c6ed015d3e316, 0x181e920a7852b9d9])
    }
}

impl RequestsEndMarker {
    pub const fn new() -> RequestsEndMarker {
        RequestsEndMarker([0xadc0e0531bb10d03, 0x9572709f31764c62])
    }
}

/// A request: its mark, its revision, and where the loader puts the answer's address (it's
/// nothing if the loader has no answer). `X`: what some requests say after that.
#[repr(C)]
pub struct Request<A: 'static, X = ()> {
    id: [u64; 4],
    revision: u64,
    answer: UnsafeCell<*const A>,
    extra: X,
}

// (Written by the loader before the kernel starts, and only read after.)
unsafe impl<A, X: Sync> Sync for Request<A, X> {}

impl<A, X> Request<A, X> {
    const fn with(mark: [u64; 2], revision: u64, extra: X) -> Request<A, X> {
        Request { id: [COMMON[0], COMMON[1], mark[0], mark[1]], revision, answer: UnsafeCell::new(core::ptr::null()), extra }
    }

    /// The loader's answer, if it gave one.
    pub fn get_response(&self) -> Option<&'static A> {
        // (Read as it is in memory now: the loader wrote it, not this program.)
        let at = unsafe { self.answer.get().read_volatile() };
        unsafe { at.as_ref() }
    }
}

/// A list the loader made: how many, and where the list of their addresses is.
fn list<T>(at: *const *const T, count: u64) -> &'static [&'static T] {
    if at.is_null() || count == 0 {
        return &[];
    }
    // (`&T` and `*const T` are the same in memory, and the loader's are never nothing.)
    unsafe { core::slice::from_raw_parts(at as *const &'static T, count as usize) }
}

// ---- The screen ------------------------------------------------------------------------

pub type FramebufferRequest = Request<FramebufferResponse>;

impl FramebufferRequest {
    pub const fn new() -> FramebufferRequest {
        Request::with([0x9d5827dcd881dd75, 0xa3148604f6fab11b], 0, ())
    }
}

#[repr(C)]
pub struct FramebufferResponse {
    revision: u64,
    count: u64,
    framebuffers: *const *const RawFramebuffer,
}

impl FramebufferResponse {
    /// The screens the firmware lit, each with its picture in memory.
    pub fn framebuffers(&self) -> impl Iterator<Item = Framebuffer> {
        let revision = self.revision;
        list(self.framebuffers, self.count).iter().map(move |&raw| Framebuffer { raw, revision })
    }
}

#[repr(C)]
struct RawFramebuffer {
    addr: *mut u8,
    width: u64,
    height: u64,
    pitch: u64,
    bpp: u16,
    memory_model: u8,
    red_mask_size: u8,
    red_mask_shift: u8,
    green_mask_size: u8,
    green_mask_shift: u8,
    blue_mask_size: u8,
    blue_mask_shift: u8,
    unused: [u8; 7],
    edid_size: u64,
    edid: *const u8,
    // (From the answer's revision 1 on.)
    mode_count: u64,
    modes: *const *const VideoMode,
}

/// One screen: where its picture is, how big, and how a pixel is laid out.
#[derive(Clone, Copy)]
pub struct Framebuffer {
    raw: &'static RawFramebuffer,
    revision: u64,
}

impl Framebuffer {
    pub fn addr(&self) -> *mut u8 {
        self.raw.addr
    }
    pub fn width(&self) -> u64 {
        self.raw.width
    }
    pub fn height(&self) -> u64 {
        self.raw.height
    }
    /// Bytes from one row to the next.
    pub fn pitch(&self) -> u64 {
        self.raw.pitch
    }
    /// Bits in a pixel.
    pub fn bpp(&self) -> u16 {
        self.raw.bpp
    }
    pub fn red_mask_shift(&self) -> u8 {
        self.raw.red_mask_shift
    }
    pub fn green_mask_shift(&self) -> u8 {
        self.raw.green_mask_shift
    }
    pub fn blue_mask_shift(&self) -> u8 {
        self.raw.blue_mask_shift
    }
    /// What the monitor says about itself (its EDID), if the firmware read it.
    pub fn edid(&self) -> Option<&'static [u8]> {
        if self.raw.edid.is_null() {
            return None;
        }
        Some(unsafe { core::slice::from_raw_parts(self.raw.edid, self.raw.edid_size as usize) })
    }
    /// The modes the firmware could have set, if the loader lists them.
    pub fn modes(&self) -> Option<&'static [&'static VideoMode]> {
        (self.revision >= 1).then(|| list(self.raw.modes, self.raw.mode_count))
    }
}

#[repr(C)]
pub struct VideoMode {
    pub pitch: u64,
    pub width: u64,
    pub height: u64,
    pub bpp: u16,
    pub memory_model: u8,
    pub red_mask_size: u8,
    pub red_mask_shift: u8,
    pub green_mask_size: u8,
    pub green_mask_shift: u8,
    pub blue_mask_size: u8,
    pub blue_mask_shift: u8,
}

// ---- Memory ----------------------------------------------------------------------------

pub type MemoryMapRequest = Request<MemoryMapResponse>;

impl MemoryMapRequest {
    pub const fn new() -> MemoryMapRequest {
        Request::with([0x67cf3d9d378a806f, 0xe304acdfc50c3c62], 0, ())
    }
}

#[repr(C)]
pub struct MemoryMapResponse {
    revision: u64,
    count: u64,
    entries: *const *const Entry,
}

impl MemoryMapResponse {
    /// Every stretch of memory and what it is, lowest first.
    pub fn entries(&self) -> &'static [&'static Entry] {
        list(self.entries, self.count)
    }
}

/// A stretch of memory: where it starts, how long it is, what it is.
#[repr(C)]
pub struct Entry {
    pub base: u64,
    pub length: u64,
    pub entry_type: EntryType,
}

#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EntryType(pub u64);

#[allow(dead_code)]
impl EntryType {
    /// Free for the kernel.
    pub const USABLE: EntryType = EntryType(0);
    pub const RESERVED: EntryType = EntryType(1);
    /// The firmware's tables: free once they've been read (Theos keeps them).
    pub const ACPI_RECLAIMABLE: EntryType = EntryType(2);
    /// The firmware's own, kept over sleep.
    pub const ACPI_NVS: EntryType = EntryType(3);
    pub const BAD_MEMORY: EntryType = EntryType(4);
    /// The loader's: these answers are in it.
    pub const BOOTLOADER_RECLAIMABLE: EntryType = EntryType(5);
    /// The kernel as loaded, and the files loaded with it.
    pub const EXECUTABLE_AND_MODULES: EntryType = EntryType(6);
    /// A screen's picture.
    pub const FRAMEBUFFER: EntryType = EntryType(7);
}

/// All memory is also mapped at its address plus this ("higher-half direct map").
pub type HhdmRequest = Request<HhdmResponse>;

impl HhdmRequest {
    pub const fn new() -> HhdmRequest {
        Request::with([0x48dcf1cb8ad2b852, 0x63984e959a98244b], 0, ())
    }
}

#[repr(C)]
pub struct HhdmResponse {
    revision: u64,
    offset: u64,
}

impl HhdmResponse {
    pub fn offset(&self) -> u64 {
        self.offset
    }
}

/// How much stack the kernel starts on (bytes): the request says, and an answer means yes.
pub type StackSizeRequest = Request<StackSizeResponse, u64>;

impl StackSizeRequest {
    pub const fn new() -> StackSizeRequest {
        Request::with([0x224ef0460a8e8926, 0xe1cb0fc25f46ea3d], 0, 0)
    }
    pub const fn with_size(mut self, bytes: u64) -> StackSizeRequest {
        self.extra = bytes;
        self
    }
}

#[repr(C)]
pub struct StackSizeResponse {
    revision: u64,
}

// ---- The boot line, the kernel's own file, the files loaded with it ---------------------------

pub type ExecutableCmdlineRequest = Request<ExecutableCmdlineResponse>;

impl ExecutableCmdlineRequest {
    pub const fn new() -> ExecutableCmdlineRequest {
        Request::with([0x4b161536e598651e, 0xb390ad4a2f1f303a], 0, ())
    }
}

#[repr(C)]
pub struct ExecutableCmdlineResponse {
    revision: u64,
    cmdline: *const c_char,
}

impl ExecutableCmdlineResponse {
    /// The words after `cmdline:` in the loader's settings.
    pub fn cmdline(&self) -> &'static CStr {
        if self.cmdline.is_null() {
            return c"";
        }
        unsafe { CStr::from_ptr(self.cmdline) }
    }
}

pub type ExecutableFileRequest = Request<ExecutableFileResponse>;

impl ExecutableFileRequest {
    pub const fn new() -> ExecutableFileRequest {
        Request::with([0xad97e90e83f1ed67, 0x31eb5d1c5ff23b69], 0, ())
    }
}

#[repr(C)]
pub struct ExecutableFileResponse {
    revision: u64,
    file: *const File,
}

impl ExecutableFileResponse {
    /// The kernel's own file.
    pub fn file(&self) -> &'static File {
        unsafe { &*self.file }
    }
}

/// A file the loader read: where it is in memory now, and where it came from.
#[repr(C)]
pub struct File {
    revision: u64,
    addr: *mut u8,
    size: u64,
    path: *const c_char,
    string: *const c_char,
    media_type: u32,
    unused: u32,
    tftp_ip: u32,
    tftp_port: u32,
    partition_index: u32,
    mbr_disk_id: u32,
    gpt_disk_id: [u8; 16],
    gpt_partition_id: [u8; 16],
    partition_uuid: [u8; 16],
}

impl File {
    pub fn addr(&self) -> *mut u8 {
        self.addr
    }
    /// Bytes.
    pub fn size(&self) -> u64 {
        self.size
    }
    /// Its path on the drive it was read from.
    pub fn path(&self) -> &'static CStr {
        if self.path.is_null() {
            return c"";
        }
        unsafe { CStr::from_ptr(self.path) }
    }
    /// The drive's own ID (its GPT's), as the sixteen bytes are on the drive; `None` for a
    /// drive without one.
    pub fn gpt_disk_id(&self) -> Option<[u8; 16]> {
        (self.gpt_disk_id != [0; 16]).then_some(self.gpt_disk_id)
    }
}

/// Files loaded with the kernel (the loader's settings name them). The request also has
/// room to name files itself, which Theos doesn't.
pub type ModuleRequest = Request<ModuleResponse, NoFilesNamed>;

/// How many files the request names itself, and where their list is: none, nowhere.
#[repr(C)]
pub struct NoFilesNamed(u64, usize);

impl ModuleRequest {
    pub const fn new() -> ModuleRequest {
        Request::with([0x3e7e279702be32af, 0xca1c4f3bd1280cee], 1, NoFilesNamed(0, 0))
    }
}

#[repr(C)]
pub struct ModuleResponse {
    revision: u64,
    count: u64,
    modules: *const *const File,
}

impl ModuleResponse {
    pub fn modules(&self) -> &'static [&'static File] {
        list(self.modules, self.count)
    }
}

// ---- The firmware's tables, and the date ------------------------------------------------------

pub type RsdpRequest = Request<RsdpResponse>;

impl RsdpRequest {
    pub const fn new() -> RsdpRequest {
        Request::with([0xc5e77b6b397e7b43, 0x27637845accdcf3c], 0, ())
    }
}

#[repr(C)]
pub struct RsdpResponse {
    revision: u64,
    address: u64,
}

impl RsdpResponse {
    /// Where ACPI's first table is (a physical address from base revision 3; before that,
    /// through the direct map: whoever reads it allows for both).
    pub fn address(&self) -> u64 {
        self.address
    }
}

pub type SmbiosRequest = Request<SmbiosResponse>;

impl SmbiosRequest {
    pub const fn new() -> SmbiosRequest {
        Request::with([0x9e9046f11e095391, 0xaa4a520fefbde5ee], 0, ())
    }
}

#[repr(C)]
pub struct SmbiosResponse {
    revision: u64,
    entry_32: u64,
    entry_64: u64,
}

impl SmbiosResponse {
    /// Where the 32-bit entry point is, if there is one.
    pub fn entry_32(&self) -> Option<u64> {
        (self.entry_32 != 0).then_some(self.entry_32)
    }
    /// And the 64-bit one.
    pub fn entry_64(&self) -> Option<u64> {
        (self.entry_64 != 0).then_some(self.entry_64)
    }
}

/// A key that only this computer has, from Theos's own loader and only with Secure Boot on
/// (`loader/src/ownkey.rs`); Limine doesn't know the request and leaves it.
pub type OwnKeyRequest = Request<OwnKeyResponse>;

impl OwnKeyRequest {
    pub const fn new() -> OwnKeyRequest {
        Request::with([0x4f574e5f4b45595f, 0x8d1c5e70a93b26f4], 0, ())
    }
}

#[repr(C)]
pub struct OwnKeyResponse {
    revision: u64,
    key: [u8; 32],
}

impl OwnKeyResponse {
    /// The key, which isn't left where the loader put it.
    pub fn take(&self) -> [u8; 32] {
        let at = &raw const self.key as *mut [u8; 32];
        // SAFETY: memory the loader gave the kernel for this answer, looked at nowhere else.
        unsafe {
            let key = at.read_volatile();
            at.write_volatile([0; 32]);
            key
        }
    }
}

/// The date and time when the computer started, from the firmware (seconds since 1970).
#[allow(dead_code)]
pub type DateAtBootRequest = Request<DateAtBootResponse>;

#[allow(dead_code)]
impl DateAtBootRequest {
    pub const fn new() -> DateAtBootRequest {
        Request::with([0x502746e184c088aa, 0xfbc5ec83e6327893], 0, ())
    }
}

#[repr(C)]
pub struct DateAtBootResponse {
    revision: u64,
    timestamp: i64,
}

#[allow(dead_code)]
impl DateAtBootResponse {
    pub fn timestamp(&self) -> u64 {
        self.timestamp.max(0) as u64
    }
}

// ---- The other cores ---------------------------------------------------------------------

/// The other cores, started by the loader and waiting: each goes to the address written in
/// its `goto_address`. (Theos's own loader does this on ARM; on a PC it leaves the cores to
/// Theos, and only Limine answers.)
pub type MpRequest = Request<MpResponse, u64>;

impl MpRequest {
    pub const fn new() -> MpRequest {
        Request::with([0x95a67b819a1b857e, 0xa0b61b723b6a73e0], 0, 0)
    }
}

#[cfg(target_arch = "x86_64")]
#[repr(C)]
pub struct MpResponse {
    revision: u64,
    flags: u32,
    bsp_lapic_id: u32,
    count: u64,
    cpus: *const *const Cpu,
}

#[cfg(target_arch = "aarch64")]
#[repr(C)]
pub struct MpResponse {
    revision: u64,
    flags: u64,
    bsp_mpidr: u64,
    count: u64,
    cpus: *const *const Cpu,
}

impl MpResponse {
    /// Every core, the one the kernel started on among them.
    pub fn cpus(&self) -> &'static [&'static Cpu] {
        list(self.cpus, self.count)
    }
    /// The core the kernel started on, as the PC's interrupt controller numbers it.
    #[cfg(target_arch = "x86_64")]
    pub fn bsp_lapic_id(&self) -> u32 {
        self.bsp_lapic_id
    }
    /// The core the kernel started on, by its MPIDR register.
    #[cfg(target_arch = "aarch64")]
    pub fn bsp_mpidr(&self) -> u64 {
        self.bsp_mpidr
    }
}

#[cfg(target_arch = "x86_64")]
#[repr(C)]
pub struct Cpu {
    pub id: u32,
    pub lapic_id: u32,
    reserved: u64,
    pub goto_address: GotoAddress,
    pub extra: AtomicU64,
}

#[cfg(target_arch = "aarch64")]
#[repr(C)]
pub struct Cpu {
    pub id: u32,
    reserved1: u32,
    pub mpidr: u64,
    reserved: u64,
    pub goto_address: GotoAddress,
    pub extra: AtomicU64,
}

/// Where a waiting core is to go: it's watching this, and leaves as soon as it's written.
#[repr(transparent)]
pub struct GotoAddress(AtomicPtr<()>);

impl GotoAddress {
    pub fn write(&self, to: unsafe extern "C" fn(&Cpu) -> !) {
        self.0.store(to as *mut (), Ordering::SeqCst);
    }
}
