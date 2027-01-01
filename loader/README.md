# loader: Theos's boot loader

Starts the Theos kernel on every kind of computer Theos runs on, in place of
[Limine](https://github.com/limine-bootloader/limine), which Theos used until December 2026.
It speaks Limine's boot protocol (base revision 3,
[limine-protocol](https://github.com/limine-bootloader/limine-protocol)), so the kernel is the
same whichever loader starts it, and sticks made before still start new kernels. Only what
Theos asks for is answered. MIT licence ([LICENSE](LICENSE)), unlike the rest of Theos.

| Built for | File on the stick | Computers |
|---|---|---|
| `x86_64-unknown-uefi` | `EFI/BOOT/grubx64.efi` (behind shim, for Secure Boot) | PCs with UEFI |
| `aarch64-unknown-uefi` | `EFI/BOOT/BOOTAA64.EFI` | The Raspberry Pi 4 (its UEFI firmware), QEMU's ARM machine |
| `i686-theos-bios.json` (`--features bios`) | The MBR and the sectors before the boot partition (`mkimg bios-install`) | PCs that start the old way (BIOS, or UEFI's compatibility mode) |

`tools/make-usb.sh` and `tools/make-esp.sh` build them (the commands are at the top of
`Cargo.toml`).

## What it does

0. (UEFI) Gives a Theos installed on one of the computer's own disks a start-up entry if the
   firmware has none for it (`src/bootentry.rs`: "Theos", first in BootOrder), since many
   firmwares only look for `\EFI\BOOT\BOOTX64.EFI` on removable drives by themselves.
1. Reads `boot/theos.conf` (or `boot/limine.conf` on an older stick: the same form; only the
   first entry's `path`, `cmdline`, `module_path` and `resolution` are used) from the
   partition it started from.
2. Decides which kernel (UEFI; `src/starts.rs`, below): the newest, `boot/kernel`, or the
   one before it, `boot/lastgood`. Reads it; with Secure Boot on, checks its signature
   (below). If it can't be started (missing, cut short, damaged, wrongly signed) and the
   other one can, the other one is; with neither, it stops with a message.
3. Places the kernel's parts where its ELF addresses say, in one run of memory, and finds its
   requests (the protocol's IDs, 8 bytes at a time).
4. Loads the files to start with (the photos the boot screen shows).
5. Chooses the screens and mode (UEFI), and sets the mode even when it's the one the screen
   is said to be in (a firmware may name a picture while it still shows text): every graphics output the firmware lit that has a
   picture in memory, the console's first, in the settings' resolution, else the one the
   firmware set (BIOS: the monitor's own from its EDID). With several monitors lit, the
   console's output is often a combined one with no picture memory (EDK2's ConSplitter):
   that one is skipped for the real ones behind it, as Limine does. (Before 2026-12-13 the
   loader took the console's output only, and stopped with "the screen has no 32-bit
   framebuffer" when a card lit two monitors.)
6. Answers: framebuffers (each with its modes and EDID), memory map, HHDM, stack size, command
   line (the settings' `cmdline`, with `theos.secureboot=1`, `=0` or `=bios` and
   `theos.started=...` put at its end by the loader itself, and any such word in the settings
   taken out: see [secureboot/README.md](../secureboot/README.md)),
   ACPI RSDP, SMBIOS, the date (ARM), the kernel's file and the disk it came from (GPT disk
   and partition IDs, which Theos uses to find its own stick), the modules, and on ARM the
   other cores.
7. Builds page tables: all memory at the HHDM (0xffff800000000000 on a PC,
   0xffff000000000000 on ARM), the framebuffers write-combined, the kernel where it's linked
   (code read-only and executable, data not executable), the switch-over code one to one.
8. Leaves the firmware and starts the kernel with the machine as the protocol describes it
   (PC: long mode, the protocol's GDT, the PAT with write-combining in entry 5, NX and write
   protection on; ARM: EL1, MAIR slot 0 write-back and slot 1 uncached normal memory, 48-bit
   tables in both halves).

### Old firmware

What a firmware of UEFI's first years may choke on, and what the loader does about it (each
is tried in the test machine by [tools/oldfirmware](../tools/README.md)):

- Files are read 1 MB at a time.
- Memory is taken as ordinary loader's memory (`EfiLoaderData`), never of a type of the
  loader's own; what in it is the kernel's is in a list the loader keeps (`own` in
  `main.rs`), for the kernel's memory map.
- Memory is taken below 4 GB while there's room.
- A key that says nothing isn't a key, and at most 64 are looked at.

### Saying where it is

`src/trail.rs`. On the screen one line, "Starting Theos: ..."; from when the picture is the
loader's, squares in the lower left corner, one more for each step (1 the screen is set,
2 about to leave the firmware, 3 out of it; the kernel goes on: 4 it has begun, 5 its memory
is ready, 6 it knows the computer; red: the loader made a mistake after leaving the
firmware). And in `boot/loader.txt`, if there is one of at least 4,096 bytes: this start's
steps with their times in its first half, the start's before in its second. It's written
over in place and never grows, and never made here: `tools/update-stick.sh` puts it on a
stick that's given a new loader to try.

### The newest kernel or the one before

An update keeps the kernel it replaces as `boot/lastgood` and writes `new 0` into
`boot/starts.txt`. The loader counts the new kernel's starts in that digit (one byte,
written over in place, before the kernel is started), and Theos writes `good` once it has
reached the desktop. So:

| `starts.txt` says | The loader writes | And starts |
|---|---|---|
| `good`, or there's no such file | nothing | the kernel |
| `new 0` | 1 | the kernel, on trial |
| `new 1` (it was started and never said good) | 2 | the one before |
| `new 2` | 3 | the kernel, its second and last try |
| `new 3` | nothing | the one before, until an update writes `new 0` again |

With no `lastgood` there's nothing to go back to: the kernel is started every time, still
on trial. What was started, and why, is told to the kernel in a boot word,
`theos.started=kernel,try,1` or `theos.started=lastgood,failed,2` (empty when nothing is
on trial; never taken from the settings file).

Holding the Down arrow or Space while Theos starts gives the choice by hand, where there
is a `lastgood`: two lines, Up and Down, Enter. The loader looks for the key at its first
moment and again once it has read the kernel. Nothing is counted for a start chosen by
hand.

The deciding is in `src/starts.rs` alone, with no firmware in it, and has its own checks:
`rustc --test loader/src/starts.rs`. The BIOS loader doesn't do any of this (it never
writes to the boot partition): it starts `boot/kernel`.

### A key of this computer's own

With Secure Boot on, and only then, the loader answers one request that isn't Limine's: a key of
32 bytes that only this computer has (`src/ownkey.rs`), with which the kernel seals what's built
on the computer itself (`build` in the Terminal). It's made the first time a kernel asks, from
the firmware's random numbers (its RNG protocol) and the processor's (`RDRAND`), and kept in the
firmware's variable `OwnPartsKey`, which can be read only until the loader leaves the firmware.
With neither source of random numbers, or a firmware that doesn't keep it, there's no answer, and
the kernel uses nothing that was built there at a start. A kernel that doesn't ask is told
nothing. Resetting the firmware's settings may lose it: then what was built is made again.

### On a PC

The other cores are left as the firmware has them: Theos starts them itself from the ACPI
MADT's list (INIT and STARTUP at the code it wakes them with after deep sleep), so the MP
request goes unanswered. (Until 22 December 2026 the loader was built for 32-bit UEFI too,
running in 32-bit protected mode and switching to long mode at the end, as the old BIOS's
loader still does: `x86.rs`, PAE, EFER.LME, paging, a far jump to 64-bit code.)

### On ARM

At EL2 (the Pi 4's firmware) it sets EL1 up and drops to it (HCR_EL2, the timers, GICv3's
system registers if there are any). The other cores come from the MADT and are started with
PSCI CPU_ON (SMC or HVC, as the FADT says), one at a time, each waiting for the first: they
take the same page tables and wait until the kernel writes where they should go
(`goto_address`). They start with their caches off, so the code they run first and what
they read are written out to memory beforehand. (PSCI may change x1-x17: KVM sets x1-x3 to
0, which once lost the loop's place and started only one core of three.)

### On the old BIOS

`src/bios/`: the MBR (`mbr.s`, 344 of its 440 bytes) reads the second stage from the sectors
after the GPT's partition array (where `mkimg bios-install` wrote it and noted where) to
0x8000. The second stage (`entry.s`, `main.rs`, `fat.rs`) switches to 32-bit protected mode
and goes back to real mode for each BIOS call: INT 13h extended reads (64 sectors at a time,
through a buffer at 0x70000), INT 15h E820 (E801 and INT 12h before it), VESA 4F00/4F01/4F02
and EDID through 4F15. It reads FAT32 (and FAT16) itself, long names included, finds the ACPI
RSDP and SMBIOS by scanning, and ends with a switch to long mode (`x86.rs`).
Theos's installer copies the sectors up to the boot partition with it, so an installed disk
starts the same way.

## Secure Boot

With Secure Boot on, the kernel must end with a signature (`src/signed.rs`: "THEOSSIG", the
signed length, the public key, an Ed25519 signature of the whole kernel) by the key built
into the loader (`mkimg sign-loader` writes it after the mark "Theos kernel signing key
(v1)"). Ed25519 (after TweetNaCl, public domain) and SHA-512 are in `src/` and shared with
`mkimg` and Theos's updater; they were checked against Python's `cryptography` package and
RFC 8032's test key. See [secureboot/README.md](../secureboot/README.md) for the whole chain
and where the signing key is kept.

## Tested (QEMU, 2026-12-11)

- 64-bit UEFI (OVMF): the development boot folder and the release image (shim, then the
  loader), 1 and 4 cores; Theos's desktop in 9.5-10 s after entering the kernel.
- Secure Boot by Theos's key (OVMF with Microsoft's keys, 28 December 2026): the key's
  certificate enrolled once, then the desktop; a changed loader signed with the same key
  starts with no question; one signed with another key is refused (`secureboot/README.md`).
- Secure Boot (OVMF with Microsoft's keys): shim's hash enrolment, then the desktop; a
  changed kernel refused.
- 32-bit UEFI (OVMF built for IA32), 2 cores (no longer built: taken out on 22 December 2026).
- Old BIOS (SeaBIOS): the release image, the screen at the monitor's 1280x800.
- ARM (QEMU's "virt", AAVMF): under KVM at EL1 (PSCI by HVC), and emulated with EL2
  (`-machine virtualization=on`, PSCI by SMC), 4 cores each.
- Two screens (2026-12-13): `QEMU_EXTRA="-device secondary-vga" ./test.sh`, OVMF lighting
  two graphics cards.

If it can't start, it says why in white on red for 30 seconds, then hands the computer back
to the firmware (which goes on to its next way of starting).

Real hardware: a Dell Latitude E6530 starts Theos from its disk and from a stick by its BIOS
stages; by UEFI it showed a black screen (2026-12-23), and the loader made for that since
hasn't been tried on it yet. An ASUS B550 PC with an RTX 3080 and two
monitors (HDMI and DisplayPort) went black (2026-12-13): the two-screen case above.
