# Secure Boot

What Theos needs to start on PCs with Secure Boot on: Microsoft-signed shim and its key
manager (from Ubuntu), the SBAT data Theos's boot loader carries, and a signature on every
kernel. Theos starts like this:

1. The PC's firmware starts **shim** (`EFI/BOOT/BOOTX64.EFI`). Shim is signed by Microsoft,
   so every PC that trusts Microsoft's third-party UEFI key starts it.
2. Shim starts **Theos's boot loader** ([`loader/`](../loader), `EFI/BOOT/grubx64.efi`, the
   name shim looks for). It carries an `.sbat` section (`sbat.csv`, added by
   `mkimg add-sbat`), which shim requires.
3. The first time, shim doesn't know the loader, so it opens its key manager (MokManager,
   `EFI/BOOT/mmx64.efi`): choose **Enroll hash from disk**, pick `THEOS-SECURE-BOOT.efi` (the
   same file as `grubx64.efi`, at the top of the stick), Continue, Yes, Reboot. From then on
   Theos just starts.
4. The loader sees that Secure Boot is on and starts the kernel (`boot/kernel`) only if it
   carries a valid signature by the key built into the loader. Otherwise it stops with a
   message saying why (not signed, signed by someone else, or changed since it was signed).

5. The loader tells the kernel what it found, as the last word of the kernel's command line:
   `theos.secureboot=1` (on: the kernel's signature was checked), `=0` (off), or `=bios`
   (started by the BIOS, which has no Secure Boot). Any such word in the boot settings is
   taken out first, so the settings file (which nothing signs) can't claim it. Settings >
   This PC's Security card, the check of this computer and the start of the log say it.

So the chain stays checked all the way to Theos itself, and the fingerprint shim keeps is the
loader's alone: a new Theos (a new kernel) needs no new approval, only a new boot loader
does, which should be rare. (The loader changed on 17 December 2026, to tell the kernel the
above: a computer that enrolled an earlier loader asks once more.)

Why a fingerprint and not a signing key for the loader: when shim approves the next program
by a key, it requires that program to have the kernel checked by shim too (shim's own check
only understands Windows-style programs, and Theos's kernel is an ELF file), and halts with
"Bootloader has not verified loaded image" otherwise; programs approved by fingerprint are
exempt. Theos's loader does its own checking instead.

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
(third), Continue, Yes, Reboot.) Theos then reached its desktop. The next start, without
`--reset-secure-boot`, keeps the approval; with one byte of the kernel's build tag changed,
the loader stopped with "Secure Boot is on, and this Theos kernel's signature doesn't match
it (the file was changed or damaged)" (2026-12-11).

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
