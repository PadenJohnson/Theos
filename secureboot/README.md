# Secure Boot

What Theos needs to start on PCs with Secure Boot on: Microsoft-signed shim and its key
manager (from Debian), the SBAT data Theos's boot loader carries, and a signature on every
kernel.

**Kept as simple as it can be** (decided 29 December 2026). Theos is a free system for
homes, and Secure Boot protects nothing there that it needs. It's kept for one reason: a PC
that has it on, as nearly every PC sold with Windows since 2012 has, starts nothing unsigned,
and turning it off is the one step in trying Theos that can cost somebody their Windows (a
drive locked with BitLocker asks for its recovery key afterwards). So: the three ways in
stay (the BIOS, UEFI, UEFI with Secure Boot on), shim is kept current, and nothing more is
built on Secure Boot than what's below.

Theos starts like this:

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

6. What a person builds on the computer itself (`build` in the Terminal) can't be signed with
   Theos's key. The loader keeps a key of the computer's own for it in the firmware, and the
   kernel uses what was built only if it's sealed with that one (since 1 January 2027;
   [the loader's page](../loader/README.md#a-key-of-this-computers-own)).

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
from disk"; on a stick with no certificate the list of files is one shorter, so one "down"
fewer there):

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

**A current shim, 29 December 2026** (Debian's 16.1 in place of Ubuntu's 15.8), in the test
machine with Secure Boot on and Microsoft's keys: the blue screen and "Enroll key from
disk" as before, with the same keys pressed, then `theos: started by UEFI with Secure Boot
on (the kernel's signature checked)`; started again on the same firmware settings, no
question; with Secure Boot off, straight to Theos. Started from the firmware's shell with
stray words after its name: the notice below for two seconds, then Theos.

## Files

| File | What it is |
|---|---|
| `shimx64.efi` | shim 16.1, signed by Microsoft twice (UEFI CA 2011 and UEFI CA 2023), from Debian's `shim-signed_1.51~1+deb13u1+16.1-2~deb13u1_amd64.deb` (`/usr/lib/shim/shimx64.efi.signed`) |
| `mmx64.efi` | MokManager for it, signed by Debian (which that shim trusts), from `shim-helpers-amd64-signed_1+16.1+2~deb13u1_amd64.deb` (`/usr/lib/shim/mmx64.efi.signed`) |
| `sbat.csv` | The SBAT data added to Theos's boot loader |

Downloaded 2026-12-29 from https://deb.debian.org/debian/pool/main/s/shim-signed/ and
.../shim-helpers-amd64-signed/ (Debian 13), and held to Debian's own signed list of
packages (`dists/trixie/InRelease`, good signatures by Debian's archive keys; its
`Packages` names both files with these sums). SHA-256 of the packages:

    3c802fa303c0e6bf126adee74028d1042e3120360d159c2c05181dc9b2f61005  shim-signed_1.51~1+deb13u1+16.1-2~deb13u1_amd64.deb
    7e950d75d5a40ecc0a99f727452ce35780b47a04d9a2cc3b1ff7c2bb316c033e  shim-helpers-amd64-signed_1+16.1+2~deb13u1_amd64.deb

and of the files here:

    e103c5d02657879f141b086ed703584d28bb9e2721b423333be085ee1b4d397b  shimx64.efi
    30ea13138310f0819c1d875fcf3a6cdce8a1607cfd7578053a2df894a41630ae  mmx64.efi

**Which shim, and why.** Fedora's until 12 December 2026, Ubuntu's 15.8 until the 29th,
Debian's 16.1 since. Two things made the 15.8 one too old to keep:

- **It stopped an ASUS Q524U before Theos's loader was reached** ("Something has gone
  seriously wrong: import_mok_state() failed: Volume Full", 28 December), with Secure Boot
  off too. The PC's record of its own start, kept for its security chip, was full, and that
  shim took it for fatal. Shim 16.0 says so and goes on
  (https://github.com/rhboot/shim/issues/654, mended by its pull request 657). Not tried on
  that laptop yet.
- **It carried only Microsoft's older signature.** The certificate behind it (UEFI CA 2011)
  ran out in June 2026: PCs that have it go on accepting what it signed, but new PCs may be
  made with only the 2023 one, and would refuse that shim. This one carries both, so it
  starts on either.

Ubuntu publishes no shim newer than 15.8 (looked for on the 29th), and Debian's is what
this project is built on. **What it costs**: some firmware (a Dell Latitude E6530's, started
from its F12 menu) hands the program it starts "load options" that aren't a file name.
Ubuntu builds shim to ignore them when it's started from a stick; Debian and Fedora don't,
so their shim takes them for the name of the next program, doesn't find it, and shows
"Failed to open \EFI\BOOT\... Not Found ... start_image() returned Not Found, falling
back to default loader" for two seconds before starting Theos's loader anyway. (Tried in
QEMU from the UEFI shell, `\EFI\BOOT\BOOTX64.EFI junk words`: those lines, then Theos.)
Harmless, and seen only where the firmware does that. Approvals already made stay: the
key a PC accepted for Theos's loader is in the PC's own settings (MokList), which any shim
reads.

`tools/make-usb.sh --kernels` puts both beside the loader in `dist/theos-usb/EFI/BOOT`, and
`tools/update-stick.sh` replaces a stick's with them when it's told to replace the loader
(`THEOS_STICK_LOADER=1`, asked of the stick's owner first), keeping the old ones beside
them as `BOOTX64.old` and `mmx64.old`.

shim is open source under a BSD-style licence: https://github.com/rhboot/shim
(source: Ubuntu's `shim` package, https://launchpad.net/ubuntu/+source/shim).

Theos's boot loader is under the MIT licence (unlike the rest of Theos, GPL-3.0), so that a
copy of it could one day be offered to Microsoft for signing, and shim left out.
