#!/usr/bin/env bash
# Build Theos for a real PC (bash version of make-usb.ps1; keep the two in step), or for a
# Raspberry Pi 4.
#
#   tools/make-usb.sh
#       -> dist/theos-usb/   files to copy onto a FAT32 USB stick (UEFI PCs)
#       -> dist/theos.img    disk image for Rufus / balenaEtcher (UEFI and old BIOS PCs)
#       -> dist/theos-small.img  the same without the Family Pack, for sticks of 1 GB or more
#   tools/make-usb.sh --pi
#       -> dist/theos-pi-usb/  the same for a Raspberry Pi 4 (or Pi 400): the 64-bit ARM build,
#                              with the Pi's UEFI firmware (tools/get-pi-firmware.sh)
#       -> dist/theos-pi.img   disk image for a USB stick (or an SD card)
#   tools/make-usb.sh --kernels
#       -> dist/theos-usb/boot/kernel and dist/theos-pi-usb/boot/kernel only, from the release
#          kernels already built, for tools/update-stick.sh between releases (the pre-push
#          hook; the images are made for a release, tools/release.sh). dist/BUILD isn't
#          touched: it says which commit the images are from.
#
# Needs only Rust (the boot loader is Theos's own, in loader/).
set -euo pipefail
cd "$(dirname "$0")/.."
pi=0
[ "${1:-}" = --pi ] && pi=1

quiet() {   # run a build; show its output only if it fails
  local out
  if ! out=$("$@" 2>&1); then printf '%s\n' "$out" >&2; echo "failed: $*" >&2; exit 1; fi
}

# The demo songs and books, as on the PC's and the Pi's sticks ($1: the stick's folder).
demo_files() {
  # The demo songs for the Music app (public-domain recordings; needs curl and FFmpeg).
  if command -v ffmpeg >/dev/null && command -v curl >/dev/null; then
    quiet tools/make-demo-music.sh "$1/music"
  else
    echo "   (demo songs left out: tools/make-demo-music.sh needs curl and FFmpeg)"
  fi
  # The demo books for the Books app (public-domain picture books and classics, most with
  # their pictures, from Project Gutenberg and Standard Ebooks).
  if command -v curl >/dev/null && quiet tools/get-demo-books.sh; then
    mkdir -p "$1/books"
    cp "$HOME/.cache/theos-books-illustrated/"*.epub "$HOME/.cache/theos-books-illustrated/CREDITS.txt" "$1/books/"
  else
    echo "   (demo books left out: tools/get-demo-books.sh needs curl, once)"
  fi
  # The natural voice for reading aloud (Piper's Kathleen, CC0 data; needs curl and python3).
  if command -v curl >/dev/null && command -v python3 >/dev/null && quiet tools/get-voice.sh; then
    mkdir -p "$1/voices"
    v=${THEOS_VOICES:-$HOME/.cache/theos-voices}
    cp "$v/"*.onnx "$v/"*.onnx.json "$v/CREDITS.txt" "$1/voices/"
  else
    echo "   (natural voice left out: tools/get-voice.sh needs curl and python3, once)"
  fi
  # What Theos listens with, for dictation: two speech networks (NVIDIA's Citrinet-256, CC BY
  # 4.0, which says whether anything was said, and Useful Sensors' Moonshine, MIT, which
  # writes the words, in two sizes: Theos listens with the bigger where the computer is
  # quick enough; needs curl and python3). And any sound a tester has put there to be heard
  # in place of the microphone (boot option "hear=NAME.pcm").
  if command -v curl >/dev/null && command -v python3 >/dev/null && quiet tools/get-listening.sh; then
    mkdir -p "$1/voices"
    v=${THEOS_VOICES:-$HOME/.cache/theos-voices}
    cp "$v/"*.listen "$v/CREDITS.txt" "$1/voices/"
    # (THEOS_LISTEN=tiny: an image without the bigger network, 123 MB, and without its credit.)
    if [ "${THEOS_LISTEN:-both}" = tiny ]; then
      rm -f "$1/voices/english-2-large.listen"
      awk '/^[A-Za-z0-9_.-]+: / { skip = ($0 ~ /^english-2-large\.listen: /) } !skip' "$v/CREDITS.txt" > "$1/voices/CREDITS.txt"
    fi
    for f in "$v/"*.pcm; do
      if [ -e "$f" ]; then cp "$f" "$1/voices/"; fi
    done
  else
    echo "   (dictation's listening files left out: tools/get-listening.sh needs curl and python3, once)"
  fi
  # Bluetooth adapters' firmware (Intel's and Realtek's need it first; from linux-firmware).
  if command -v curl >/dev/null && quiet tools/get-bt-firmware.sh; then
    cp -r "${THEOS_FIRMWARE:-$HOME/.cache/theos-firmware}" "$1/firmware"
  else
    echo "   (Bluetooth firmware left out: tools/get-bt-firmware.sh needs curl, once)"
  fi
}

# The Family Pack (public-domain photos, films, songs and picture books, made once by
# tools/make-family-pack.py into ~/.cache/theos-family/pack) in the stick's "family" folder,
# laid out as Theos storage is: Theos copies it into storage the first time it has some
# (src/family.rs), so it comes with every new Theos ($1: the stick's folder).
family_files() {
  local pack=${THEOS_FAMILY:-$HOME/.cache/theos-family/pack}
  if [ ! -d "$pack/Photos" ] && command -v python3 >/dev/null && command -v ffmpeg >/dev/null; then
    quiet python3 tools/make-family-pack.py --no-zip
  fi
  if [ -d "$pack/Photos" ]; then
    # Linked, not copied, where the two are on the same disk: nothing here writes to them,
    # and copying the pack's 950 MB took 194 s on the Raspberry Pi 4 (twice a push: the PC's
    # stick and the Pi's), linking it 0.2 s. Copied where they can't be linked.
    local how=-rl
    mkdir -p "$1/family/Photos/Family Pack"
    if ! cp $how "$pack/Photos/." "$1/family/Photos/Family Pack/" 2>/dev/null; then
      how=-r
      rm -rf "$1/family"
      mkdir -p "$1/family/Photos/Family Pack"
      cp $how "$pack/Photos/." "$1/family/Photos/Family Pack/"
    fi
    cp $how "$pack/Videos" "$pack/Music" "$pack/Books" "$1/family/"
  else
    echo "   (the Family Pack left out: tools/make-family-pack.py needs python3, FFmpeg and the internet, once)"
  fi
}

# The boot partition's size in MiB for the folder $1: what's in it and 128 MiB more (a new
# kernel is written beside the old one when Theos updates itself), in 64 MiB steps, 192 at
# least.
boot_mib() {
  local used; used=$(du -sm "$1" | cut -f1)
  local mib=$(( (used + 128 + 63) / 64 * 64 ))
  [ $mib -lt 192 ] && mib=192
  echo $mib
}

# tools/ would otherwise inherit the kernel's bare-metal target from .cargo/config.toml.
host=$(cd tools/mkimg && rustc -vV | sed -n 's/^host: //p')
mkimg=tools/mkimg/target/$host/release/mkimg

# The kernel goes on the stick without its symbol table (1.6 MB that nothing on the stick
# reads, which matters on older sticks' 64 MiB boot partition). The build's own copy keeps it,
# so `mkimg sym` can still name the functions behind a crash screen's addresses. Then it's
# signed: with Secure Boot on, Theos's boot loader starts only kernels signed with the key it
# carries (made the first time in ~/.config/theos/kernel-signing.key; see secureboot/README.md).
put_kernel() { quiet "$mkimg" strip "$1" "$2.unsigned"; "$mkimg" sign-kernel "$2.unsigned" "$2"; rm "$2.unsigned"; }

# Theos's own boot loader (loader/, its own workspace) for UEFI target $1, carrying the key
# kernels are signed with, at $2.
put_loader() {
  (cd loader && quiet cargo build --release --target "$1")
  "$mkimg" sign-loader "loader/target/$1/release/theosboot.efi" "$2"
}

# Secure Boot (secureboot/README.md): the loader $1 made the one shim starts, $2
# (EFI/BOOT/grubx64.efi: with an .sbat section), and signed with Theos's own Secure Boot key
# where this computer has `sbsign` and `openssl`. The key's certificate goes at the top of
# the stick, $3, as THEOS-SECURE-BOOT.cer: a PC with Secure Boot on is asked to accept it
# once ("Enroll key from disk"), and then starts every loader of Theos's signed with that
# key, this one and those after it. The loader's copy THEOS-SECURE-BOOT.efi stays beside it
# for accepting this one loader by its fingerprint ("Enroll hash from disk"), which is all
# there is where the loader couldn't be signed.
# The key is made the first time, in ~/.config/theos/secure-boot.key with its certificate
# beside it (or where THEOS_SECURE_BOOT_KEY says), never in the repository: keep a copy
# somewhere safe, since a PC that accepted its certificate asks again for a loader signed
# with any other.
sb_key=${THEOS_SECURE_BOOT_KEY:-$HOME/.config/theos/secure-boot.key}
sb_crt=${sb_key%.key}.crt
sbsign=$(command -v sbsign 2>/dev/null || true)
[ -n "$sbsign" ] || { [ -x "$HOME/.cache/tools/sbsign/root/usr/bin/sbsign" ] && sbsign=$HOME/.cache/tools/sbsign/root/usr/bin/sbsign; } || true
secure_loader() {
  "$mkimg" add-sbat "$1" "$2" secureboot/sbat.csv
  rm -f "$3/THEOS-SECURE-BOOT.cer"
  if [ -n "$sbsign" ] && command -v openssl > /dev/null; then
    if [ ! -f "$sb_key" ] || [ ! -f "$sb_crt" ]; then
      mkdir -p "$(dirname "$sb_key")"
      (umask 077; openssl req -new -x509 -newkey rsa:2048 -nodes -sha256 -days 36500 -subj "/CN=Theos boot loader/" \
        -addext "extendedKeyUsage=codeSigning" -keyout "$sb_key" -out "$sb_crt" 2> /dev/null)
      echo "   (a key for Secure Boot was made: $sb_key, its certificate beside it. Keep a copy somewhere safe.)"
    fi
    "$sbsign" --key "$sb_key" --cert "$sb_crt" --output "$2.signed" "$2" > /dev/null 2>&1 && mv "$2.signed" "$2" \
      && openssl x509 -in "$sb_crt" -outform DER -out "$3/THEOS-SECURE-BOOT.cer" \
      || { rm -f "$2.signed" "$3/THEOS-SECURE-BOOT.cer"; echo "   (the boot loader couldn't be signed with the Secure Boot key: a PC accepts it by its fingerprint)"; }
  else
    echo "   (no sbsign or openssl here: the boot loader isn't signed with a Secure Boot key; a PC accepts it by its fingerprint)"
  fi
  cp "$2" "$3/THEOS-SECURE-BOOT.efi"
}

# For old BIOS PCs: its two stages, put into the disk image $1 (the first in the MBR, the
# second before the boot partition).
bios_install() {
  (cd loader && quiet cargo build --release --target i686-theos-bios.json --features bios --bin theosboot-bios --bin theosboot-mbr)
  "$mkimg" bios-install "$1" loader/target/i686-theos-bios/release/theosboot-mbr loader/target/i686-theos-bios/release/theosboot-bios
}

if [ "${1:-}" = --kernels ]; then
  (cd tools/mkimg && quiet cargo build --release --target "$host")
  mkdir -p dist/theos-usb/boot dist/theos-pi-usb/boot
  put_kernel target/x86_64-theos/release/theos dist/theos-usb/boot/kernel
  # (The Raspberry Pi's only when asked, `--kernels --pi`: an ordinary push builds the PC's
  # alone, and a Pi kernel left from an older build isn't passed off as this one.)
  pik=${PI_TARGET_DIR:-target}/aarch64-unknown-none/release/theos
  [ "${2:-}" = --pi ] && [ -f "$pik" ] && put_kernel "$pik" dist/theos-pi-usb/boot/kernel
  # The sticks' boot loaders too, as a release makes them (seconds to build): beside the
  # kernels, for tools/update-stick.sh to put on a stick when it's asked to
  # (THEOS_STICK_LOADER=1). A stick's loader is otherwise left as it is.
  mkdir -p dist/theos-usb/EFI/BOOT dist/theos-pi-usb/EFI/BOOT
  # (And shim with its key manager, which start the PC's loader where Secure Boot is on:
  # replaced on a stick with the loader, when one of them is a newer one.)
  cp secureboot/shimx64.efi dist/theos-usb/EFI/BOOT/BOOTX64.EFI
  cp secureboot/mmx64.efi dist/theos-usb/EFI/BOOT/mmx64.efi
  put_loader x86_64-unknown-uefi dist/theos-usb/theosboot.efi
  secure_loader dist/theos-usb/theosboot.efi dist/theos-usb/EFI/BOOT/grubx64.efi dist/theos-usb
  rm dist/theos-usb/theosboot.efi
  put_loader aarch64-unknown-uefi dist/theos-pi-usb/EFI/BOOT/BOOTAA64.EFI
  echo "Ready: the sticks' kernels and boot loaders in dist/theos-usb and dist/theos-pi-usb"
  exit 0
fi

if [ $pi = 1 ]; then
  echo "1/4 Building the kernel for 64-bit ARM (release)..."
  CARGO_TARGET_DIR=${PI_TARGET_DIR:-target} quiet cargo build --release --target aarch64-unknown-none
  echo "2/4 Building the image tool and the boot loader, getting the Raspberry Pi 4's UEFI firmware..."
  (cd tools/mkimg && quiet cargo build --release --target "$host")
  fw=$(tools/get-pi-firmware.sh)
  fw5=$(tools/get-pi-firmware.sh --pi5)
  echo "3/4 Assembling dist/theos-pi-usb ..."
  stage=dist/theos-pi-usb
  rm -rf "$stage"
  mkdir -p "$stage/EFI/BOOT" "$stage/boot"
  # At the top: the Pi's start files and its UEFI firmware (config.txt says to start it).
  cp -r "$fw"/. "$stage"/
  # And the Raspberry Pi 5's (its start files are in its EEPROM): its firmware under its own
  # name, its device tree, and config.txt in sections, each Pi reading its own.
  cp "$fw5/RPI_EFI.fd" "$stage/RPI5_EFI.fd"
  cp "$fw5/bcm2712-rpi-5-b.dtb" "$stage/"
  {
    echo "[pi4]"
    tr -d '\r' < "$fw/config.txt"
    echo
    echo "[pi5]"
    echo "armstub=RPI5_EFI.fd"
    echo "device_tree_address=0x1f0000"
    echo "device_tree_end=0x210000"
    echo "framebuffer_depth=32"
    echo "disable_overscan=1"
    echo "# (USB sticks and keyboards get their full current whatever the power supply says.)"
    echo "usb_max_current_enable=1"
    echo
    echo "[all]"
  } > "$stage/config.txt"
  put_loader aarch64-unknown-uefi "$stage/EFI/BOOT/BOOTAA64.EFI"
  put_kernel "${PI_TARGET_DIR:-target}/aarch64-unknown-none/release/theos" "$stage/boot/kernel"
  cp theos.conf "$stage/boot/theos.conf"
  demo_files "$stage"
  family_files "$stage"
  sed 's/$/\r/' > "$stage/THEOS-README.txt" <<'README'
Theos for the Raspberry Pi 4 and 5 - bootable USB files
=======================================================
Copy everything in this folder onto a USB stick formatted as FAT32 (an MBR partition of
type 0xEF works best), keeping the folder structure. Plug the stick into the Raspberry Pi 4
(or Pi 400), with no SD card in, a USB keyboard and mouse, and a screen on the HDMI port
next to the power socket, then turn it on.

The Raspberry Pi logo appears first (its UEFI firmware, from github.com/pftf/RPi4 on a Pi 4
and github.com/worproject/rpi5-uefi on a Pi 5), then Theos. The Pi 4 has no clock that keeps
time while it's off: set the time in Settings. A Pi 5 (new, untried) needs its EEPROM up to
date to start from USB.

See docs/raspberry-pi.md in the Theos project for the full guide.
README
  echo "4/4 Building dist/theos-pi.img ..."
  "$mkimg" piimg dist/theos-pi.img "$stage" "$(boot_mib "$stage")"
  "$mkimg" check dist/theos-pi.img
  dirty=""; git diff --quiet HEAD -- || dirty="+"
  echo "$(git rev-parse HEAD)$dirty" > dist/BUILD-pi
  size=$(du -m dist/theos-pi.img | cut -f1)
  echo
  echo "Ready:"
  echo "  dist/theos-pi-usb/  copy onto a FAT32 stick"
  echo "  dist/theos-pi.img   $size MB, write with Raspberry Pi Imager or balenaEtcher"
  exit 0
fi

echo "1/4 Building the kernel (release)..."
quiet cargo build --release

echo "2/4 Building the image tool and the boot loader..."
(cd tools/mkimg && quiet cargo build --release --target "$host")

echo "3/4 Assembling dist/theos-usb ..."
stage=dist/theos-usb
rm -rf "$stage"
mkdir -p "$stage/EFI/BOOT" "$stage/boot"
# Secure Boot (see secureboot/README.md and tools/secureboot.ps1): the firmware starts shim,
# shim starts Theos's boot loader (with an .sbat section, signed with Theos's Secure Boot
# key), and the first time shim's key manager is shown that key's certificate,
# THEOS-SECURE-BOOT.cer at the top of the stick (or the loader's own copy there,
# THEOS-SECURE-BOOT.efi, for its fingerprint); the loader then checks the kernel's signature.
cp secureboot/shimx64.efi "$stage/EFI/BOOT/BOOTX64.EFI"
cp secureboot/mmx64.efi "$stage/EFI/BOOT/mmx64.efi"
put_loader x86_64-unknown-uefi "$stage/theosboot.efi"
secure_loader "$stage/theosboot.efi" "$stage/EFI/BOOT/grubx64.efi" "$stage"
rm "$stage/theosboot.efi"
put_kernel target/x86_64-theos/release/theos "$stage/boot/kernel"
# Same boot entry as development, without the test photos.
cp theos.conf "$stage/boot/theos.conf"
demo_files "$stage"
family_files "$stage"
# CRLF line ends, like the Windows build, so Notepad shows it properly.
sed 's/$/\r/' > "$stage/THEOS-README.txt" <<'EOF'
Theos - bootable USB files
==========================
Copy everything in this folder (EFI, boot, music, books, voices and firmware) onto a USB stick formatted as FAT32,
keeping the folder structure. Then boot the PC from the stick.

Secure Boot can stay on. The first time, a blue screen says "Verification failed":
press Enter, then any key. In "Shim UEFI key management" choose "Enroll key from disk",
the stick (THEOSBOOT), then THEOS-SECURE-BOOT.cer, then "Continue", "Yes" and "Reboot".
After that Theos starts normally, and so does every later Theos on that PC.
(If the stick has no THEOS-SECURE-BOOT.cer: "Enroll hash from disk" and
THEOS-SECURE-BOOT.efi do the same for this one version of the boot loader.)

See docs\real-pc-guide.md in the Theos project for the full guide.
EOF

echo "4/4 Building dist/theos.img ..."
"$mkimg" usbimg dist/theos.img "$stage" "$(boot_mib "$stage")"
# Make the image bootable on legacy BIOS PCs too.
bios_install dist/theos.img
"$mkimg" check dist/theos.img
# The same without the Family Pack, for small sticks (1 GB and more): what's left is Theos, its
# demo songs and books, the voice and the firmware. (Encyclopedias were never in the images;
# the Encyclopedia keeps one from a USB drive, or brings one up to date, later.)
if [ -d "$stage/family" ]; then
  echo "   and dist/theos-small.img, without the Family Pack ..."
  mv "$stage/family" "$stage.family"
  "$mkimg" usbimg dist/theos-small.img "$stage" "$(boot_mib "$stage")"
  mv "$stage.family" "$stage/family"
  bios_install dist/theos-small.img
  "$mkimg" check dist/theos-small.img
fi
# Which commit this is (publish-usb.sh checks it); "+" when built with uncommitted changes.
dirty=""; git diff --quiet HEAD -- || dirty="+"
echo "$(git rev-parse HEAD)$dirty" > dist/BUILD

size=$(du -m dist/theos.img | cut -f1)
echo
echo "Ready:"
echo "  dist/theos-usb/   copy onto a FAT32 stick (UEFI PCs)"
echo "  dist/theos.img    $size MB, write with Rufus or balenaEtcher (UEFI + BIOS)"
[ -f dist/theos-small.img ] && echo "  dist/theos-small.img  $(du -m dist/theos-small.img | cut -f1) MB, the same without the Family Pack (small sticks)"
