#!/usr/bin/env bash
# The apps a person opens first, each opened once in the test machine on a fresh copy of a
# library (so nothing is remembered from a run before: Photos makes every thumbnail anew, on
# every core), and Theos's log read for an app that stopped, a fault, or a line that should
# be there and isn't. (tools/appwalk.sh goes on from here: it does one thing in each app.)
#
# Why: Photos was stopped for a week in December 2026, on any library whose thumbnails
# weren't remembered (a photo decoded on another core asked one of Theos's parts in Bravo,
# which an app's shared work wasn't allowed), and nothing told until a person opened it on
# a real computer. Run this before a new Theos goes onto a stick.
#
# Usage: tools/appcheck.sh [--x86] [--no-build] [--library IMG] [App ...]
#   Default: the 64-bit ARM build under KVM, as on a Raspberry Pi 4 or 5 (QEMU_AARCH64 names
#   the QEMU if it isn't `qemu-system-aarch64`): about a minute an app. --x86: the PC's,
#   emulated: several minutes an app on a Pi. The first app's run builds Theos (the release
#   build, as on a stick) unless --no-build.
#   The library: an exFAT image (default ~/.cache/theos-test/famlib.img, the Family Pack:
#   tools/make-family-pack.py; its photos and films, so Music and Books open on nothing).
#   A copy is used, in memory (/dev/shm) where there is one.
#   Apps: as the menu names them, spaces as underscores (default: the list below).
# It ends with how many were as they should be, and with a failure if any wasn't. Each
# app's log and picture are in test-out/appcheck-<App>/.
cd "$(dirname "$0")/.." || exit 1

arch=arm
build=1
library=$HOME/.cache/theos-test/famlib.img
apps=()
while [ $# -gt 0 ]; do
  case "$1" in
    --x86) arch=x86 ;;
    --no-build) build=0 ;;
    --library) library=$2; shift ;;
    -*) echo "appcheck: no such option: $1" >&2; exit 2 ;;
    *) apps+=("$1") ;;
  esac
  shift
done
[ ${#apps[@]} -gt 0 ] || apps=(Photos Videos Music Books Pinch Mail Calendar Files Writer Spreadsheets Paint Discover Show_me_how Settings Calculator)
[ -f "$library" ] || { echo "appcheck: no library image at $library (see --library)" >&2; exit 2; }

if [ $arch = arm ]; then
  machine=(--arm --qemu "${QEMU_AARCH64:-qemu-system-aarch64}")
  limit=90; settle=20000
else
  machine=()
  limit=420; settle=240000
fi
room=/dev/shm; [ -d $room ] && [ -w $room ] || room=${TMPDIR:-/tmp}

# What an app must have said by the time it has settled (besides having been opened).
must() {
  case "$1" in
    Photos) echo "all photos loaded" ;;
    *) echo "theos: open ${1//_/ }" ;;
  esac
}

good=0; bad=()
for app in "${apps[@]}"; do
  out=test-out/appcheck-$app
  run=$room/appcheck-$$-$app.img
  cp "$library" "$run" || { echo "appcheck: couldn't copy the library to $run" >&2; exit 1; }
  nb=(); [ $build = 1 ] || nb=(--no-build)
  ./test.sh "${machine[@]}" --release "${nb[@]}" --smp 4 --usb kbd tablet --resolution 1024x768 --no-boot-photos \
    --internal "nvme:$run" --cmdline "open=$app" --wait-for "theos: desktop ready" --seconds $limit --out "$out" \
    --events "wait:$settle" "shot:$app" --expect "theos: desktop ready" "theos: open ${app//_/ }" "$(must "$app")" > "$out.log" 2>&1
  status=$?
  build=0
  rm -f "$run"
  rm -rf "$out/esp" "$out"/*.fd
  log=$out/serial.log
  why=
  if [ ! -f "$log" ]; then
    why="Theos didn't start (see $out.log)"
  elif wrong=$(grep -a -m 1 -E "KERNEL PANIC|(^| )user: .* stopped: |(^| )guard: .* stopped|didn't answer for" "$log"); then
    why=$wrong
  elif [ $status != 0 ]; then
    why="a line that should be in its log isn't (see the end of $out.log)"
  fi
  if [ -z "$why" ]; then
    good=$((good + 1))
    echo "ok    ${app//_/ }"
  else
    bad+=("$app")
    echo "FAIL  ${app//_/ }: $why"
  fi
done
echo "appcheck: $good of ${#apps[@]} apps as they should be"
[ ${#bad[@]} = 0 ]
