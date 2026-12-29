#!/usr/bin/env bash
# Update a plugged-in Theos USB stick to the newly built Theos, keeping everything else on it.
# Run by the pre-push hook (.githooks/pre-push) at every push (after tools/make-usb.sh
# --kernels, or a release's images); also by hand: tools/update-stick.sh   (Linux, needs udisksctl)
#
# A PC stick gets the PC's Theos (dist/theos-usb), a Raspberry Pi stick the 64-bit ARM one
# (dist/theos-pi-usb, from tools/make-usb.sh --pi): which one the stick has now decides.
#
# A Theos stick has two partitions: THEOSBOOT (FAT32: the boot loader and the kernel, plus the
# log and diagnostics Theos saves there with F12 then S) and THEOS (the user's photos, music,
# documents and settings). Only boot/kernel on THEOSBOOT is replaced: copied in as kernel.new,
# checked byte for byte, then renamed over the old one, so a pulled stick never ends up with
# half a kernel. (An older stick's 64 MiB THEOSBOOT may not have room for both: then the new
# kernel is written over the old one, checked, and written again if it doesn't match.)
#
# The kernel it replaces is kept beside it as boot/lastgood, if it has reached the desktop
# from this stick (boot/starts.txt says "good", or there's no such file), and boot/starts.txt
# then says "new 0": Theos's boot loader counts the new kernel's starts there, and goes back
# to the one before if the new one doesn't reach the desktop (src/starts.rs,
# loader/src/starts.rs). A stick whose loader is from before that starts the new kernel as
# it always did; the kept kernel costs it nothing but room.
#
# The stick's boot loader is left as it is, unless THEOS_STICK_LOADER=1 says to replace it
# (asked of the stick's owner first: with Secure Boot on, each PC then asks once to accept the
# new loader, as when the stick was made). Then Theos's own loader on the stick
# (EFI/BOOT/grubx64.efi behind shim, and its copy THEOS-SECURE-BOOT.efi at the top; on a
# Raspberry Pi's stick EFI/BOOT/BOOTAA64.EFI) is replaced by the one tools/make-usb.sh
# --kernels built: copied in beside the old one, checked, then switched; the old one is kept
# on the stick as grubx64.old (BOOTAA64.old) and in ~/.cache/theos-stick-backup. Shim and
# its key manager (EFI/BOOT/BOOTX64.EFI and mmx64.efi, other people's programs that start
# Theos's loader where Secure Boot is on: secureboot/README.md) are replaced the same way
# when the project's are other than the stick's. A stick
# that starts by Limine has no such file and is left alone. A new loader gets boot/loader.txt
# beside it, 4 KB it writes its steps into at each start by UEFI (loader/src/trail.rs), so a
# start that never comes back can be read here afterwards; without that file it writes nothing.
# Nothing else on THEOSBOOT is touched, and THEOS is never written. The log the stick carries is copied out first (to
# $THEOS_STICK_LOGS, default ~/.cache/theos-stick-logs) so the last test run isn't lost.
# Both partitions are unmounted at the end, so the stick can be pulled out straight away.
# A stick made before Theos was renamed (2026-12-11) has SOLONBOOT and SOLON instead, and its
# log may be SOLONLOG.TXT; it's updated the same way, and its labels are left as they are.
set -uo pipefail
cd "$(dirname "$0")/.."

logs=${THEOS_STICK_LOGS:-$HOME/.cache/theos-stick-logs}
say() { echo "update-stick: $*"; }

# (For trying this script: THEOS_STICK_DIR=<folder> stands for a stick's mounted boot
# partition, with no device looked for, mounted or unmounted; THEOS_STICK_KERNEL=<file> is
# the new kernel, and THEOS_STICK_FREE=<bytes> the room the folder is taken to have.)
test_dir=${THEOS_STICK_DIR:-}
if [ -z "$test_dir" ]; then
command -v udisksctl >/dev/null || { say "udisksctl not found; stick not updated"; exit 0; }
for name in THEOS SOLON; do
  boot=$(readlink -f /dev/disk/by-label/${name}BOOT 2>/dev/null)
  [ -n "$boot" ] && [ -b "$boot" ] && break
done
if [ -z "$boot" ] || [ ! -b "$boot" ]; then
  say "no Theos stick plugged in; nothing to update"
  exit 0
fi
bootlabel=${name}BOOT
disk=/dev/$(lsblk -no PKNAME "$boot" 2>/dev/null | head -1)
user_part=$(readlink -f /dev/disk/by-label/$name 2>/dev/null)
else
  boot="" bootlabel=THEOSBOOT disk=$test_dir user_part=""
fi

unmount_all() {
  [ -z "$test_dir" ] || return 0
  for p in "$boot" "$user_part"; do
    [ -n "$p" ] && [ -b "$p" ] && findmnt -rn -S "$p" >/dev/null && udisksctl unmount -b "$p" >/dev/null 2>&1
  done
  if findmnt -rn -S "$boot" >/dev/null || { [ -n "$user_part" ] && findmnt -rn -S "$user_part" >/dev/null; }; then
    say "couldn't unmount the stick; eject it before pulling it out"
  else
    say "the stick is unmounted and can be pulled out"
  fi
}

# Mount the boot partition (or use it where the desktop already mounted it).
if [ -n "$test_dir" ]; then
  mnt=$test_dir
else
  mnt=$(findmnt -rn -o TARGET -S "$boot" | head -1)
  if [ -z "$mnt" ]; then
    udisksctl mount -b "$boot" >/dev/null || { say "couldn't mount $boot"; exit 1; }
    mnt=$(findmnt -rn -o TARGET -S "$boot" | head -1)
  fi
fi
# (boot/theos.conf: Theos's own boot loader; boot/limine.conf: a stick made before it, which
# Limine starts. Either starts the new kernel.)
if [ ! -f "$mnt/boot/kernel" ] || { [ ! -f "$mnt/boot/theos.conf" ] && [ ! -f "$mnt/boot/limine.conf" ]; }; then
  say "$boot is labelled $bootlabel but has no boot/kernel and boot/theos.conf; left alone"
  unmount_all
  exit 1
fi

# Which Theos a kernel file is, from the marks inside it: "0.9, build 1342 (d7d038c)".
theos_of() {
  local v c
  v=$(grep -a -o -m1 'THEOS-VERSION:[0-9.]*:[0-9]*;' "$1" 2>/dev/null | head -1 | sed -E 's/THEOS-VERSION:([0-9.]*):([0-9]*);/\1, build \2/')
  c=$(grep -a -o -m1 'THEOS-KERNEL:[0-9a-f]*' "$1" 2>/dev/null | head -1 | cut -d: -f2)
  if [ -n "$v" ]; then echo "$v ($c)"; else echo "$c"; fi
}

# A PC's stick or a Raspberry Pi's: the kernel's processor (ELF machine 0xB7: 64-bit ARM).
if [ "$(od -An -tx1 -j18 -N1 "$mnt/boot/kernel" | tr -d ' ')" = b7 ]; then
  kernel=dist/theos-pi-usb/boot/kernel kind="Raspberry Pi" make="tools/make-usb.sh --kernels --pi (or THEOS_PI_TOO=1 with a push)"
else
  kernel=dist/theos-usb/boot/kernel kind=PC make="tools/make-usb.sh --kernels"
fi
kernel=${THEOS_STICK_KERNEL:-$kernel}
if [ ! -f "$kernel" ]; then
  say "this is a $kind stick, but there's no $kernel (run $make first)"
  unmount_all
  exit 1
fi
# Only a kernel built from what's checked out goes on a stick: a push builds the PC's alone,
# and the Raspberry Pi's kernel in dist/ may be one from an older day. (THEOS_STICK_ANY=1 puts
# on whatever is there.)
if [ -z "${THEOS_STICK_KERNEL:-}" ] && [ "${THEOS_STICK_ANY:-}" != 1 ]; then
  built=$(grep -a -o -m1 'THEOS-KERNEL:[0-9a-f]*' "$kernel" 2>/dev/null | head -1 | cut -d: -f2)
  head=$(git rev-parse HEAD 2>/dev/null)
  if [ -n "$built" ] && [ -n "$head" ] && [ "${head#"$built"}" = "$head" ]; then
    say "the $kind kernel in dist/ is Theos $(theos_of "$kernel"), not what's checked out now (${head:0:7}); this stick is left as it is (the $kind's kernel is made by: $make)"
    unmount_all
    exit 0
  fi
fi

# Keep the stick's last log (and the diagnostics saved with it) if it's one we haven't kept.
# (All of them together: the one saved with F12 then S, the one Theos leaves when it's turned
# off from its menu, which is the only one a computer without a keyboard gives, the one
# from when an app last stopped, the ones from before a sleep and from "Check this
# computer", those an installed Theos left on the computer's own disk, and an older one from
# before the rename if it's still there.)
here=()
for n in THEOSLOG.TXT LASTLOG.TXT STOPPED.TXT SLEEPLOG.TXT CHECKUP.TXT SOLONLOG.TXT DISK-LASTLOG.TXT DISK-THEOSLOG.TXT DISK-STOPPED.TXT boot/loader.txt; do [ -f "$mnt/$n" ] && here+=("$n"); done
if [ ${#here[@]} -gt 0 ] && [ -z "$test_dir" ]; then
  mkdir -p "$logs"
  last=$(ls -1dt "$logs"/*/ 2>/dev/null | head -1) # the newest kept
  new=0
  for n in "${here[@]}"; do
    if [ -z "$last" ] || ! cmp -s "$mnt/$n" "$last/${n##*/}"; then new=1; fi
  done
  if [ $new = 1 ]; then
    dest="$logs/$(date +%Y-%m-%d_%H%M%S)"
    mkdir -p "$dest"
    for n in "${here[@]}"; do cp "$mnt/$n" "$dest"/ 2>/dev/null; done
    for f in "$mnt"/NV*.BIN "$mnt"/NV*.ROM "$mnt"/FWEDID.BIN; do [ -f "$f" ] && cp "$f" "$dest"/; done
    say "the stick's log was copied to $dest"
  fi
fi

# The boot loader, when asked for (see above).
new_loader() {
  [ "${THEOS_STICK_LOADER:-}" = 1 ] || return 0
  local src dst name copy
  if [ "$kind" = PC ]; then
    src=dist/theos-usb/EFI/BOOT/grubx64.efi dst=$mnt/EFI/BOOT/grubx64.efi name=grubx64
  else
    src=dist/theos-pi-usb/EFI/BOOT/BOOTAA64.EFI dst=$mnt/EFI/BOOT/BOOTAA64.EFI name=BOOTAA64
  fi
  src=${THEOS_STICK_LOADER_FILE:-$src}
  if [ ! -f "$src" ]; then say "no new boot loader at $src (run $make first); the stick's is left as it is"; return 0; fi
  if [ ! -f "$dst" ]; then say "this stick has no $(basename "$dst") (it starts by another loader); its loader is left as it is"; return 0; fi
  # (Theos's own: it carries the mark its key follows.)
  if ! grep -a -q "Theos kernel signing key" "$dst"; then say "the stick's $(basename "$dst") isn't Theos's own loader; left as it is"; return 0; fi
  if cmp -s "$src" "$dst"; then say "the stick already has this boot loader"; return 0; fi
  if [ -z "$test_dir" ]; then
    copy=${THEOS_STICK_BACKUP:-$HOME/.cache/theos-stick-backup}/$(date +%Y-%m-%d_%H%M%S)_loader
    mkdir -p "$copy" && cp "$dst" "$copy"/ && { [ ! -f "$mnt/THEOS-SECURE-BOOT.efi" ] || cp "$mnt/THEOS-SECURE-BOOT.efi" "$copy"/; }
    say "the stick's boot loader was copied to $copy"
  fi
  cp "$src" "$dst.new" && sync
  if ! cmp -s "$src" "$dst.new"; then
    rm -f "$dst.new"
    say "the new boot loader's copy on the stick didn't match; the old one is still there"
    return 0
  fi
  cp "$dst" "$mnt/EFI/BOOT/$name.old" && sync
  mv "$dst.new" "$dst" && sync
  # (Its copy at the top, which a PC with Secure Boot on is shown to accept.)
  if [ "$kind" = PC ] && [ -f "$mnt/THEOS-SECURE-BOOT.efi" ]; then
    cp "$src" "$mnt/THEOS-SECURE-BOOT.new" && sync && cmp -s "$src" "$mnt/THEOS-SECURE-BOOT.new" && mv "$mnt/THEOS-SECURE-BOOT.new" "$mnt/THEOS-SECURE-BOOT.efi" && sync
    rm -f "$mnt/THEOS-SECURE-BOOT.new"
  fi
  # (And the certificate of the key the loader is signed with, where it is: a PC that's
  # shown it once starts every later loader signed with that key without asking.)
  local cer=dist/theos-usb/THEOS-SECURE-BOOT.cer how="with Secure Boot on, a PC asks once to accept it"
  if [ "$kind" = PC ] && [ -z "${THEOS_STICK_LOADER_FILE:-}" ] && [ -f "$cer" ]; then
    cp "$cer" "$mnt/THEOS-SECURE-BOOT.new" && sync && cmp -s "$cer" "$mnt/THEOS-SECURE-BOOT.new" && mv "$mnt/THEOS-SECURE-BOOT.new" "$mnt/THEOS-SECURE-BOOT.cer" && sync
    rm -f "$mnt/THEOS-SECURE-BOOT.new"
    how="with Secure Boot on, a PC asks once more: \"Enroll key from disk\", THEOS-SECURE-BOOT.cer; after that it starts later boot loaders of Theos's without asking"
  fi
  [ -f "$mnt/boot/loader.txt" ] || { head -c 4096 /dev/zero | tr '\0' ' ' > "$mnt/boot/loader.txt" && sync; }
  say "the stick has Theos's new boot loader (the one it had is beside it as $name.old); $how"
}
new_loader

# Shim and its key manager, with the loader (see above): each copied in beside the old one,
# checked, then switched; the old one kept on the stick (BOOTX64.old, mmx64.old) and in
# ~/.cache/theos-stick-backup. Only on a stick that starts Theos's own loader behind shim.
new_shim() {
  [ "${THEOS_STICK_LOADER:-}" = 1 ] && [ "$kind" = PC ] || return 0
  [ -f "$mnt/EFI/BOOT/grubx64.efi" ] && grep -a -q "Theos kernel signing key" "$mnt/EFI/BOOT/grubx64.efi" || return 0
  local f src dst copy=""
  for f in BOOTX64.EFI mmx64.efi; do
    src=dist/theos-usb/EFI/BOOT/$f dst=$mnt/EFI/BOOT/$f
    [ -f "$src" ] && [ -f "$dst" ] || continue
    cmp -s "$src" "$dst" && continue
    if [ -z "$test_dir" ]; then
      [ -n "$copy" ] || copy=${THEOS_STICK_BACKUP:-$HOME/.cache/theos-stick-backup}/$(date +%Y-%m-%d_%H%M%S)_shim
      mkdir -p "$copy" && cp "$dst" "$copy"/
    fi
    cp "$src" "$dst.new" && sync
    if ! cmp -s "$src" "$dst.new"; then
      rm -f "$dst.new"
      say "the new $f's copy on the stick didn't match; the old one is still there"
      continue
    fi
    cp "$dst" "$mnt/EFI/BOOT/${f%.*}.old" && sync
    mv "$dst.new" "$dst" && sync
    say "the stick has the project's $f now (the one it had is beside it as ${f%.*}.old${copy:+, and in $copy})"
  done
}
new_shim

if cmp -s "$kernel" "$mnt/boot/kernel"; then
  say "the stick ($disk) already has this Theos"
  unmount_all
  exit 0
fi
need=$(stat -c %s "$kernel")
rm -f "$mnt/boot/kernel.new" "$mnt/boot/lastgood.new" "$mnt/boot/starts.new"
room() { if [ -n "${THEOS_STICK_FREE:-}" ]; then echo "$THEOS_STICK_FREE"; else echo $(( $(stat -f -c '%a * %S' "$mnt") )); fi; }
old=$(stat -c %s "$mnt/boot/kernel" 2>/dev/null || echo 0)

# The kernel that's there now, kept as the one to go back to (boot/lastgood), if it has
# reached the desktop from this stick: starts.txt says "good", or there's no such file. One
# that was still on trial ("new" and a count) isn't kept: the one before it stays. It's
# copied, not renamed, so there's a boot/kernel at every moment (a stick whose loader is an
# older one knows no other).
says=$(head -c 6 "$mnt/boot/starts.txt" 2>/dev/null | tr -d '\r\n')
case "$says" in new\ [0-9]) proven=0 ;; *) proven=1 ;; esac
if [ $proven = 1 ]; then
  was=$(stat -c %s "$mnt/boot/lastgood" 2>/dev/null || echo 0)
  if [ $(( $(room) + was )) -ge $(( need + old )) ]; then
    rm -f "$mnt/boot/lastgood"
    if cp "$mnt/boot/kernel" "$mnt/boot/lastgood.new" && sync && cmp -s "$mnt/boot/kernel" "$mnt/boot/lastgood.new" && mv "$mnt/boot/lastgood.new" "$mnt/boot/lastgood" && sync; then
      say "the Theos the stick had ($(theos_of "$mnt/boot/lastgood")) is kept as the one to go back to"
      [ -z "${THEOS_STICK_FREE:-}" ] || THEOS_STICK_FREE=$(( THEOS_STICK_FREE + was - old ))
    else
      rm -f "$mnt/boot/lastgood.new"
      say "the Theos the stick had couldn't be kept beside the new one (the copy failed)"
    fi
  else
    say "$bootlabel has no room to keep the Theos it had beside the new one ($(( $(room) / 1048576 )) MB free)"
  fi
fi
# With a kernel to go back to, the new one is on trial: said before it's switched in (until
# then it's the old kernel that's counted as new, which does no harm).
on_trial() {
  [ -f "$mnt/boot/lastgood" ] || return 0
  printf 'new 0\r\n(Theos keeps count here. An update wrote "new 0"; the boot loader counts this version'"'"'s starts in that digit; Theos writes "good" once it has reached the desktop. A version that doesn'"'"'t get there is followed by the one before it, boot/lastgood.)\r\n' > "$mnt/boot/starts.new" \
    && mv "$mnt/boot/starts.new" "$mnt/boot/starts.txt" && sync
}

free=$(room)
if [ "$free" -lt "$need" ]; then
  if [ $((free + old)) -lt "$need" ]; then
    say "not enough room on $bootlabel for the new kernel ($((need / 1048576)) MB needed, $(((free + old) / 1048576)) MB free with the old one gone); stick not updated"
    unmount_all
    exit 1
  fi
  # No room for both: over the old one (a stick pulled out right now would need this run again).
  say "$bootlabel has no room for two kernels ($((free / 1048576)) MB free); writing over the old one"
  on_trial
  for try in 1 2; do
    cp "$kernel" "$mnt/boot/kernel" && sync
    if [ "$(sha256sum < "$kernel")" = "$(sha256sum < "$mnt/boot/kernel")" ]; then
      say "the $kind stick ($disk) now has Theos $(theos_of "$kernel")"
      unmount_all
      exit 0
    fi
    say "the copy on the stick didn't match (try $try)"
  done
  say "the stick's kernel is damaged: run tools/update-stick.sh again before booting from it"
  unmount_all
  exit 1
fi
cp "$kernel" "$mnt/boot/kernel.new" && sync
if [ "$(sha256sum < "$kernel")" != "$(sha256sum < "$mnt/boot/kernel.new")" ]; then
  rm -f "$mnt/boot/kernel.new"
  say "the copy on the stick didn't match; the old kernel is still there"
  unmount_all
  exit 1
fi
on_trial
mv "$mnt/boot/kernel.new" "$mnt/boot/kernel" && sync
say "the $kind stick ($disk) now has Theos $(theos_of "$kernel")"
unmount_all
exit 0
