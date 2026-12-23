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
  kernel=dist/theos-pi-usb/boot/kernel kind="Raspberry Pi" make="tools/make-usb.sh --kernels"
else
  kernel=dist/theos-usb/boot/kernel kind=PC make="tools/make-usb.sh --kernels"
fi
kernel=${THEOS_STICK_KERNEL:-$kernel}
if [ ! -f "$kernel" ]; then
  say "this is a $kind stick, but there's no $kernel (run $make first)"
  unmount_all
  exit 1
fi

# Keep the stick's last log (and the diagnostics saved with it) if it's one we haven't kept.
# (All of them together: the one saved with F12 then S, the one Theos leaves when it's turned
# off from its menu, which is the only one a computer without a keyboard gives, the ones
# from before a sleep and from "Check this computer", and an older one from before the
# rename if it's still there.)
here=()
for n in THEOSLOG.TXT LASTLOG.TXT SLEEPLOG.TXT CHECKUP.TXT SOLONLOG.TXT; do [ -f "$mnt/$n" ] && here+=("$n"); done
if [ ${#here[@]} -gt 0 ] && [ -z "$test_dir" ]; then
  mkdir -p "$logs"
  last=$(ls -1dt "$logs"/*/ 2>/dev/null | head -1) # the newest kept
  new=0
  for n in "${here[@]}"; do
    if [ -z "$last" ] || ! cmp -s "$mnt/$n" "$last/$n"; then new=1; fi
  done
  if [ $new = 1 ]; then
    dest="$logs/$(date +%Y-%m-%d_%H%M%S)"
    mkdir -p "$dest"
    for n in "${here[@]}"; do cp "$mnt/$n" "$dest"/ 2>/dev/null; done
    for f in "$mnt"/NV*.BIN "$mnt"/NV*.ROM "$mnt"/FWEDID.BIN; do [ -f "$f" ] && cp "$f" "$dest"/; done
    say "the stick's log was copied to $dest"
  fi
fi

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
