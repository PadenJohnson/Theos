# Secure Boot

What Theos needs to start on PCs with Secure Boot on: Microsoft-signed shim and its key
manager (from Ubuntu), the SBAT data Theos's boot loader carries, and a signature on every
kernel. Theos starts like this:

1. The PC's firmware starts **shim** (`EFI/BOOT/BOOTX64.EFI`). Shim is signed by Microsoft,
   so every PC that trusts Microsoft's third-party UEFI key starts it.
2. Shim starts **Theos's boot loader** ([`loader/`](../loader), `EFI/BOOT/grubx64.efi`, the
   name shim looks for). It carries an `.sbat` section (`sbat.csv`, added by
   `mkimg add-sbat`), which shim requires, and it's signed, the way Windows programs are
   signed, with Theos's own Secure Boot key (`sbsign`, in `tools/make-usb.sh`).
3. The first time, shim doesn't know that key, so it opens its key manager (MokManager,
   `EFI/BOOT/mmx64.efi`): choose **Enroll key from disk**, pick `THEOS-SECURE-BOOT.cer` (the
   key's certificate, at the top of the stick), Continue, Yes, Reboot. From then on that PC
   starts this boot loader of Theos's and every later one signed with the same key, with no
   question. (Or **Enroll hash from disk** and `THEOS-SECURE-BOOT.efi`, the same file as
   `grubx64.efi`: that accepts this one loader by its fingerprint, and is all a stick offers
   whose loader couldn't be signed, such as one made on Windows.)
4. The loader sees that Secure Boot is on and starts the kernel (`boot/kernel`) only if it
   carries a valid signature by the key built into the loader. Otherwise it stops with a
   message saying why (not signed, signed by someone else, or changed since it was signed).

5. The loader tells the kernel what it found, as the last word of the kernel's command line:
   `theos.secureboot=1` (on: the kernel's signature was checked), `=0` (off), or `=bios`
   (started by the BIOS, which has no Secure Boot). Any such word in the boot settings is
   taken out first, so the settings file (which nothing signs) can't claim it. Settings >
   This PC's Security card, the check of this computer and the start of the log say it.

So the chain stays checked all the way to Theos itself: a new Theos (a new kernel) needs no
new approval, and since 28 December 2026 a new boot loader needs none either on a PC that
has accepted the key.

**By a key, since 28 December 2026; by each loader's fingerprint before.** When shim
approves the next program by a key, it requires that program to take part in the checking:
to hand shim what it loads, through shim's own protocol, before it takes the computer; a
loader that never does is stopped with "Bootloader has not verified loaded image". (Programs
approved by fingerprint are exempt, which is why Theos used fingerprints at first.) Shim's
check only understands Windows-style programs, and Theos's kernel is an ELF file, so the
loader can't hand it the kernel. It hands shim its own file, which shim checks as it did to
start it (`tell_shim` in `loader/src/main.rs`), and goes on checking the kernel itself, with
the Ed25519 key it carries, as before. What's trusted is the same as it was: whoever holds
Theos's keys.

One thing to know about shim's protocol: its functions are called the way Unix programs
call theirs, not the way the firmware's are. Called the firmware's way, `verify` took its
values from the wrong registers and the PC stopped inside shim with a general protection
fault (seen in the test machine).

The Secure Boot key lives where the kernel's does, on the computer that builds Theos and
never in the repository: `~/.config/theos/secure-boot.key`, an RSA key of 2,048 bits, with
its certificate `secure-boot.crt` beside it (or where `THEOS_SECURE_BOOT_KEY` says);
`tools/make-usb.sh` makes them the first time. **Keep a copy somewhere safe:** a PC that
accepted this certificate asks again for a loader signed with any other key.

## The kernel's signature

The last 128 bytes of a signed kernel file are its signature: "THEOSSIG", how many bytes
before it are signed (the whole kernel), the Ed25519 public key it was signed with, and the
Ed25519 signature (RFC 8032). Nothing in an ELF file points past its end, so loaders that
don't know about it (Limine, on sticks made before Theos had its own loader) start the kernel
as before. The format is in [`loader/src/signed.rs`](../loader/src/signed.rs); Ed25519 and
SHA-512 are in `loader/src/` too, shared by the loader, `mkimg` and Theos itself.

- `tools/make-usb.sh` (and `.ps1`) sign the kernel (`mkimg sign-kernel`) and write the
  public key into the loader (`mkimg sign-loader`, after the mark "Theos kernel signing key
  (v1)").
- The secret key lives on the computer that builds Theos, never in the repository:
  `~/.config/theos/kernel-signing.key` (32 bytes; `%USERPROFILE%\.config\theos\` on
  Windows, or wherever `THEOS_SIGNING_KEY` says). `mkimg` makes one the first time. **Keep a
  copy somewhere safe:** sticks made with a key start, with Secure Boot on, only kernels
  signed with that key. A lost key means a new boot loader (a new key in it), and every PC
  with Secure Boot on would have to approve the new loader's fingerprint once more.
- `mkimg check-signature <kernel> <loader.efi>` says whether a kernel is signed with the key
  a loader carries.
- Theos's own updater (Settings, from a USB drive) refuses a kernel signed with a different
  key from the one the installed loader carries, since that computer couldn't start it with
  Secure Boot on.

The settings file (`boot/theos.conf`: which kernel, its command line, the photos loaded with
it, the screen resolution) and those photos aren't signed: they choose among what the signed
kernel does, and can't change its code.

## Tests

`./test.sh --secure-boot --reset-secure-boot --boot-stick <copy of dist/theos.img>` boots
with Fedora's or Debian's OVMF Secure Boot firmware and Microsoft's keys. The first start
stops in shim's key manager; it was driven with `--events` and its screens read from the
serial log (one arrow key is lost after the first Enter, so three "down"s reach "Enroll hash
from disk"):

    --seconds 30 --events key:ret wait:3000 key:down wait:1000 key:down wait:1000 key:down
    wait:1000 key:ret wait:4000 key:ret wait:4000 key:down wait:1000 key:down wait:1000
    key:ret wait:4000 key:down wait:1000 key:ret wait:3000 key:down wait:1000 key:ret
    wait:3000 key:ret wait:70000

(Enter at "Verification failed", "Enroll hash from disk", the stick, THEOS-SECURE-BOOT.efi
(third), Continue, Yes, Reboot; for "Enroll key from disk" one "down" fewer at the first
menu and one fewer in the list of files, where THEOS-SECURE-BOOT.cer is second. The
firmware's settings, with what was enrolled, are kept in the `--out` folder: a second start
that should find the key enrolled has to name the same one.) Theos then reached its desktop. The next start, without
`--reset-secure-boot`, keeps the approval; with one byte of the kernel's build tag changed,
the loader stopped with "Secure Boot is on, and this Theos kernel's signature doesn't match
it (the file was changed or damaged)" (2026-12-11).

**The key way, 28 December 2026**, all in the test machine with Secure Boot on and
Microsoft's keys: with Theos's certificate enrolled once, the loader signed with its key
started Theos (`theos: started by UEFI with Secure Boot on (the kernel's signature
checked)`); **a changed loader signed with the same key started with no question**, on the
firmware settings that held the certificate; a loader signed with someone else's key was
refused ("Verification failed"); the fingerprint way still works for the signed loader; and
the loader starts as before with Secure Boot off, on the ARM machine, and under
`tools/oldfirmware` with every fault. Not tried on a real PC.

## Files

| File | What it is |
|---|---|
| `shimx64.efi` | shim 15.8, signed by Microsoft (UEFI CA 2011), from Ubuntu's `shim-signed_1.59+15.8-0ubuntu2_amd64.deb` (`/usr/lib/shim/shimx64.efi.signed.latest`) |
| `mmx64.efi` | MokManager from the same package (signed by Canonical, which that shim trusts) |
| `sbat.csv` | The SBAT data added to Theos's boot loader |

Downloaded 2026-12-12 from https://mirror.math.princeton.edu/pub/ubuntu/pool/main/s/shim-signed/shim-signed_1.59+15.8-0ubuntu2_amd64.deb
(deb SHA-256 `f8ed71ce2d91a304b6d5eb84997f846f331b554578bc02dbfe78e13ad8ac81a9`).

SHA-256 of the files here:

    4c89145e958cf592a6f16552eadf112ef2c1c525e2435c2761e6a99fa88188b3  shimx64.efi
    5f9fc41db3dfe3b581fc20cae696af82c5ca21e96071ec9c4c28ee4a15f989d8  mmx64.efi

**Why Ubuntu's and not Fedora's** (used until 2026-12-12): some firmware (a Dell Latitude
E6530's, started from its F12 menu) hands the program it starts "load options" that aren't a
file name. Fedora's shim took them for the name of the next program, didn't find it, and
showed "Failed to open \EFI\BOOT\... Not Found ... start_image() returned Not Found, falling
back to default loader" for two seconds before starting Theos's loader anyway. Ubuntu builds
shim with `DISABLE_REMOVABLE_LOAD_OPTIONS`: started as `EFI/BOOT/BOOTX64.EFI` from a stick, it
ignores load options and goes straight to the loader. (Tried in QEMU from the UEFI shell,
`\EFI\BOOT\BOOTX64.EFI junk`: Fedora's printed those lines, Ubuntu's didn't.) Approvals
already made stay: the fingerprint shim keeps for Theos's loader is in the PC's own settings
(MokList), which either shim reads.

shim is open source under a BSD-style licence: https://github.com/rhboot/shim
(source: Ubuntu's `shim` package, https://launchpad.net/ubuntu/+source/shim).

Theos's boot loader is under the MIT licence (unlike the rest of Theos, GPL-3.0), so that a
copy of it could one day be offered to Microsoft for signing, and shim left out.
