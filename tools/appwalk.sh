#!/usr/bin/env bash
# A walk through the apps: each opened in the test machine on a fresh copy of a library with
# something in every folder, its main thing done (a photo opened, a song played, a page
# written and saved...), Theos turned off, started again on the same library, and what was
# made looked for. Theos's log is read each time for the lines that say it happened, and for
# an app that stopped.
#
# Why: on 28 December 2026 two things were found by hand on a laptop that nothing here had
# looked at: Photos stopped at its first new thumbnail, for a week, and a log couldn't be
# saved to a stick that already held one, for two weeks. tools/appcheck.sh opens each app
# and looks no further; this does one thing in each, and comes back for it.
#
# Usage: tools/appwalk.sh [--no-build] [--library IMG] [--list] [App ...]
#   The 64-bit ARM build under KVM, as on a Raspberry Pi 4 or 5 (QEMU_AARCH64 names the QEMU
#   if it isn't `qemu-system-aarch64`): a minute or two an app. The first app's run builds
#   Theos (as ./test.sh does) unless --no-build.
#   The library: an exFAT image (default ~/.cache/theos-test/review.img). A copy is used, in
#   memory (/dev/shm) where there is one, and kept between an app's two starts.
#   Apps: as the menu names them, spaces as underscores (default: every one that has a walk
#   below; --list names them and says what each walk does).
# It ends with how many walks went as they should, and with a failure if any didn't. Each
# app's logs and pictures are in test-out/appwalk-<App>/ (first.log, again.log, *.png).
#
# A walk is written below as: what's done (events, as ./test.sh takes them: the screen is
# 1024 by 768 and the pointer is put on a dot of it with `point:X,Y@1024x768`), the lines the
# log must then have (each an `grep -E` pattern), and the same for the second start.
cd "$(dirname "$0")/.." || exit 1

build=1
library=$HOME/.cache/theos-test/review.img
list=0
apps=()
while [ $# -gt 0 ]; do
  case "$1" in
    --no-build) build=0 ;;
    --library) library=$2; shift ;;
    --list) list=1 ;;
    -*) echo "appwalk: no such option: $1" >&2; exit 2 ;;
    *) apps+=("$1") ;;
  esac
  shift
done
# (The PC's kernel, for the walk on the emulated PC, is built by itself.)
build_pc=$build

P=@1024x768
# plan App: sets `what` (said by --list), `first` and `again` (events), `said_first` and
# `said_again` (what the log must hold after each), `made` (files that must be in the
# library after the first start, by name, with something in them; `name:words` if it must
# hold those words), and `open_again` (the app to open at the second start, if not the
# same), and `stick` (what fills a USB stick plugged in for the walk, if one is: a function
# handed the folder). An app with no walk: returns 1.
plan() {
  what= first=() again=() said_first=() said_again=() made=() open_again=$1 stick=
  case "$1" in
    Photos)
      what="a photo opened; its small pictures remembered at the next start"
      first=("point:144,253$P" dblclick wait:6000 key:esc wait:1500)
      said_first=("all photos loaded" "photos: [1-9][0-9]* thumbnails kept for next time")
      again=(wait:6000)
      said_again=("photos: [1-9][0-9]* thumbnails remembered" "all photos loaded") ;;
    Videos)
      what="a film played, paused, gone forward in and closed; the log saying each, and what was found in every film"
      first=("point:128,160$P" click wait:9000 key:spc wait:1500 key:spc wait:2500 key:right wait:4000 key:esc wait:2500)
      said_first=("videos: [1-9][0-9]* videos found in [0-9]+ ms \([1-9]" "videos: playing \"" "theos: click at [0-9]+,[0-9]+: Videos, at "
        "videos: \".*\" \([0-9]+ KB\) looked into in [0-9]+ ms: [0-9]+x[0-9]+" "videos: the picture for [0-9]+ s ready [0-9]+ ms after"
        "videos: paused at [0-9]+ s of" "videos: playing from [0-9]+ s" "videos: went to [0-9]+ s of [0-9]+ s \(from"
        "videos: closed \".*\" at [0-9]+ s of [0-9]+ s: [1-9][0-9]* pictures shown") ;;
    Music)
      what="a song played, paused, played again and gone forward in; the log saying each, and how the songs were looked into"
      first=("point:99,146$P" dblclick wait:7000 key:spc wait:1500 key:spc wait:2500 key:right wait:3000)
      said_first=("music: [1-9][0-9]* songs found in [0-9]+ ms \([1-9]" "music: playing \"" "theos: click at [0-9]+,[0-9]+: Music, at "
        "music: [1-9][0-9]* songs looked into" "music: paused at [0-9]+ s of"
        "music: playing again from [0-9]+ s" "music: went to [0-9]+ s of [0-9]+ s; sound from there after [0-9]+ ms") ;;
    Books)
      what="a book opened to read"
      first=("point:99,211$P" click wait:7000)
      said_first=("books: [1-9][0-9]* found" "books: reading \"") ;;
    Writer)
      what="a page written and saved; the file in the library afterwards"
      first=("point:925,72$P" click wait:4000 "type:Walked here" wait:1000 key:ctrl+s wait:3000 "type:Walk" key:ret wait:5000)
      said_first=("Writer: saved new \"Walk\.docx\"")
      made=("Walk.docx") ;;
    Spreadsheets)
      what="a sheet filled in and saved; the file in the library afterwards"
      first=("point:909,72$P" click wait:4000 "type:42" key:ret wait:1000 key:ctrl+s wait:3000 "type:Walk" key:ret wait:5000)
      said_first=("docs: new spreadsheet" "docs: saved new \"Walk\.")
      made=("Walk.xlsx") ;;
    Paint)
      what="a picture drawn on and saved; the file in the library afterwards"
      first=("point:938,72$P" click wait:4000 "point:400,400$P" down wait:400 "point:500,450$P" wait:400 "point:600,400$P" wait:400 up wait:1500 key:ctrl+s wait:3000 "type:Walk" key:ret wait:5000)
      said_first=("Paint: saved new \"Walk\.png\"")
      made=("Walk.png") ;;
    PDF)
      what="a new PDF, a blank page added to its first, saved; the file in the library afterwards, two Letter pages"
      first=("point:923,72$P" click wait:5000 "point:56,152$P" click wait:3000 key:ctrl+s wait:3000 "type:Walk" key:ret wait:6000)
      said_first=("PDF: saved new \"Walk\.pdf\"")
      made=("Walk.pdf:/Count 2" "Walk.pdf:/MediaBox [0 0 612 792]") ;;
    Calculator)
      what="a sum worked out; what it showed read again at the next start"
      first=("type:2+3" key:ret wait:3000)
      said_first=("bravo: Calculator made ready")
      again=(wait:3000)
      said_again=("bravo: Calculator: what it remembered was read") ;;
    Settings)
      what="the clock set to 24 hours; kept at the next start"
      first=("point:149,211$P" click wait:2500 "point:834,227$P" click wait:3000)
      said_first=("settings: Settings \{.*clock24: true")
      again=(wait:2000)
      said_again=("settings: Settings \{.*clock24: true") ;;
    Files)
      what="a folder made"
      first=("point:370,157$P" click wait:4000 "type:Walked" key:ret wait:4000)
      said_first=("files: Created \"Walked\"") ;;
    Calendar)
      what="an event added; in the calendar's file afterwards"
      first=("point:853,664$P" click wait:4000 "type:Walk day" key:ret wait:5000)
      made=("Calendar.txt:Walk day") ;;
    Notes)
      what="a note written; in the notes' file afterwards"
      first=("point:290,183$P" click wait:3000 "type:Walk note" wait:6000)
      made=("Notes.txt:Walk note") ;;
    Mail)
      what="a message saved as a file, brought on a stick, found and opened"
      stick=mail_stick
      first=("point:300,178$P" click wait:4000)
      said_first=("mail: 1 mailbox file\(s\) found" "mail: \"Walk\.eml\" has 1 message\(s\)") ;;
    Discover)
      what="the day's article read; among the articles read afterwards"
      first=("point:918,318$P" click wait:6000)
      said_first=("discover: [1-9][0-9]* encyclopedia file\(s\) found" "discover: \".+\" \([1-9][0-9]* bytes\)")
      made=("Discoveries.txt:	0") ;;
    Pinch)
      what="a recipe written and saved; in the cook book's file afterwards"
      first=("point:783,71$P" click wait:3000 "type:Walk soup" wait:1000 "point:679,253$P" click wait:1500 "point:866,661$P" click wait:4000)
      made=("Pinch.txt:== Walk soup" "Pinch.txt:Type: Soups and stews") ;;
    Show_me_how)
      what="a guide opened"
      first=("point:510,326$P" click wait:3000)
      said_first=("guide: \"Play music\"") ;;
    Terminal)
      what="six of its tests of Theos run"
      first=("type:test limits" key:ret wait:15000)
      said_first=("bravo selftest: all 7 checks as they should be") ;;
    Save_to_a_stick)
      what="on the emulated PC: the log saved (F12, then S) to a stick that already holds one" ;;
    *) return 1 ;;
  esac
}
all=(Photos Videos Music Books Writer Spreadsheets Paint PDF Files Calendar Notes Mail Discover Pinch Show_me_how Calculator Settings Terminal Save_to_a_stick)

# What a walk's stick holds. (Mail's: one message, saved as a mail program saves one.)
mail_stick() {
  printf '%s\r\n' 'From: Ann Walker <ann@example.org>' 'To: Sam <sam@example.org>' 'Subject: The walk on Sunday' \
    'Date: Sun, 27 Dec 2026 10:15:00 -0500' 'MIME-Version: 1.0' 'Content-Type: text/plain; charset=utf-8' '' \
    'Sam,' '' 'Shall we walk by the river on Sunday? Bring the dog.' '' 'Ann' > "$1/Walk.eml"
}

if [ $list = 1 ]; then
  for app in "${all[@]}"; do plan "$app" && printf '%-14s %s\n' "${app//_/ }" "$what"; done
  exit 0
fi
[ ${#apps[@]} -gt 0 ] || apps=("${all[@]}")
[ -f "$library" ] || { echo "appwalk: no library image at $library (see --library)" >&2; exit 2; }
room=/dev/shm; [ -d $room ] && [ -w $room ] || room=${TMPDIR:-/tmp}
machine=(--arm --qemu "${QEMU_AARCH64:-qemu-system-aarch64}")
# (tools/ would otherwise take the kernel's bare-metal target from .cargo/config.toml.)
host=$(cd tools/mkimg && rustc -vV | sed -n 's/^host: //p')
mkimg=tools/mkimg/target/$host/release/mkimg
[ -x "$mkimg" ] || (cd tools/mkimg && cargo build -q --release --target "$host") || exit 1

# start OUT APP LOG events...: Theos started on the run's library with APP opened, the
# events sent; its log kept as OUT/LOG. The status of ./test.sh.
start() {
  local out=$1 app=$2 log=$3; shift 3
  local nb=(); [ $build = 1 ] || nb=(--no-build)
  ./test.sh "${machine[@]}" "${nb[@]}" --smp 4 --usb kbd tablet "${plugged[@]}" --resolution 1024x768 --no-boot-photos \
    --internal "nvme:$run" --cmdline "open=$app" --wait-for "theos: desktop ready" --seconds 150 --out "$out" \
    --events "$@" > "$out.$log.out" 2>&1
  local status=$?
  build=0
  [ -f "$out/serial.log" ] && cp "$out/serial.log" "$out/$log"
  rm -rf "$out/esp" "$out"/*.fd
  return $status
}

# missing LOG patterns...: the first pattern the log doesn't hold, or an app that stopped.
missing() {
  local log=$1; shift
  [ -f "$log" ] || { echo "Theos didn't start"; return; }
  local wrong
  if wrong=$(grep -a -m 1 -E "KERNEL PANIC|(^| )user: .* stopped: |(^| )guard: .* stopped|didn't answer for" "$log"); then echo "$wrong"; return; fi
  for want in "$@"; do
    grep -a -q -E -- "$want" "$log" || { echo "the log has no line like: $want"; return; }
  done
}

# The log saved (F12, then S) by a Theos started from the computer's own disk, to a USB stick
# that already holds a log and somebody's notes: the stick's log must be the new one, and the
# notes as they were. On the emulated PC (some ten minutes on a Raspberry Pi), with the PC's
# kernel as shipped; the disk is made of the boot loader tools/make-usb.sh --kernels left
# and that kernel. What went wrong, or nothing.
save_to_a_stick() {
  local out=test-out/appwalk-Save_to_a_stick s=$room/appwalk-$$-stick nb=()
  [ -f dist/theos-usb/EFI/BOOT/grubx64.efi ] || { echo "there's no boot loader in dist/theos-usb (tools/make-usb.sh --kernels makes one)"; return; }
  rm -rf "$out" "$s"; mkdir -p "$out" "$s/disk/EFI/BOOT" "$s/disk/boot" "$s/stick"
  # (Built first, if it's to be: the disk carries the same kernel the machine starts. Whether
  # it's to be is as the walk was asked, whatever walks came before: they build the other
  # kernel, the test machine's, once, and until 29 December 2026 that once was taken for this
  # one's too, so a whole walk tried the stick with whatever PC kernel was last built.)
  if [ $build_pc = 1 ]; then
    ./test.sh --release --seconds 1 --out "$out" --expect "theos: kernel entered" > "$out.build.out" 2>&1
    # (A build that stopped leaves the kernel of before where it was: nothing to try the stick with.)
    if grep -q "cargo build failed\|^error" "$out.build.out"; then echo "the PC's kernel couldn't be built (see the end of $out.build.out)"; rm -rf "$s"; return; fi
  fi
  local kernel=target/x86_64-theos/release/theos
  [ -f "$kernel" ] || { echo "there's no PC kernel at $kernel (./test.sh --release builds it)"; rm -rf "$s"; return; }
  cp dist/theos-usb/EFI/BOOT/* "$s/disk/EFI/BOOT/" && cp "$kernel" "$s/disk/boot/kernel" && cp theos.conf "$s/disk/boot/theos.conf"
  printf 'an old log, saved before\r\n' > "$s/stick/THEOSLOG.TXT"
  printf "notes of the stick's owner\\r\\n" > "$s/stick/NOTES.TXT"
  "$mkimg" usbimg "$s/disk.img" "$s/disk" 256 > /dev/null 2>&1 && "$mkimg" fatstick "$s/stick.img" "$s/stick" 300 > /dev/null 2>&1 || { echo "the disk and stick images couldn't be made"; rm -rf "$s"; return; }
  ./test.sh --release --no-build --smp 4 --internal "nvme:$s/disk.img" --usb kbd tablet "rwdisk:$s/stick.img" --no-boot-photos \
    --wait-for "theos: desktop ready" --seconds 500 --out "$out" --events wait:40000 key:f12 wait:5000 type:s wait:30000 shot:first > "$out.first.out" 2>&1
  build_pc=0
  [ -f "$out/serial.log" ] && cp "$out/serial.log" "$out/first.log"
  rm -rf "$out/esp" "$out"/*.fd
  local why
  why=$(missing "$out/first.log" "theos: desktop ready" "diagnostics: Saved THEOSLOG\.TXT.* on USBSTICK")
  if [ -z "$why" ]; then
    grep -a -q "theos: kernel entered (Theos" "$s/stick.img" || why="the stick's THEOSLOG.TXT isn't the new log afterwards"
    grep -a -q "notes of the stick's owner" "$s/stick.img" || why="the stick's NOTES.TXT is gone afterwards"
  fi
  rm -rf "$s"
  echo "$why"
}

good=0; bad=()
for app in "${apps[@]}"; do
  if [ "$app" = Save_to_a_stick ]; then
    why=$(save_to_a_stick)
    if [ -z "$why" ]; then good=$((good + 1)); echo "ok    Save to a stick: the log saved to a stick that already holds one"; else bad+=("$app"); echo "FAIL  Save to a stick: $why"; fi
    continue
  fi
  if ! plan "$app"; then echo "FAIL  ${app//_/ }: there's no walk for it (--list names those there are)"; bad+=("$app"); continue; fi
  out=test-out/appwalk-$app
  run=$room/appwalk-$$-$app.img
  rm -rf "$out"; mkdir -p "$out"
  cp "$library" "$run" || { echo "appwalk: couldn't copy the library to $run" >&2; exit 1; }
  why=
  # (A stick for the walk, if it has one: made here, looked at only by Theos, and thrown away.)
  plugged=()
  if [ -n "$stick" ]; then
    rm -rf "$room/appwalk-$$-usb" "$room/appwalk-$$-usb.img"; mkdir -p "$room/appwalk-$$-usb"
    "$stick" "$room/appwalk-$$-usb"
    "$mkimg" fatstick "$room/appwalk-$$-usb.img" "$room/appwalk-$$-usb" 300 > /dev/null 2>&1 || { echo "appwalk: the walk's stick couldn't be made" >&2; exit 1; }
    plugged=("disk:$room/appwalk-$$-usb.img")
  fi
  start "$out" "$app" first.log wait:9000 "${first[@]}" wait:3000 shot:first
  why=$(missing "$out/first.log" "theos: desktop ready" "${said_first[@]}")
  # What it made: in the library itself, read as another computer would read it.
  for one in "${made[@]}"; do
    [ -z "$why" ] || break
    name=${one%%:*}; words=; [ "$one" = "$name" ] || words=${one#*:}
    rm -f "$out/made"
    "$mkimg" exfat-get "$run" "$name" "$out/made" > /dev/null 2>&1
    if [ ! -s "$out/made" ]; then
      why="the library has no \"$name\" with anything in it afterwards"
    elif [ -n "$words" ] && ! grep -a -q -F -- "$words" "$out/made"; then
      why="the library's \"$name\" doesn't hold \"$words\" afterwards"
    fi
  done
  if [ -z "$why" ] && [ ${#again[@]} -gt 0 ]; then
    start "$out" "$open_again" again.log wait:9000 "${again[@]}" wait:3000 shot:again
    why=$(missing "$out/again.log" "theos: desktop ready" "${said_again[@]}")
    [ -z "$why" ] || why="started again: $why"
  fi
  rm -f "$run"
  rm -rf "$room/appwalk-$$-usb" "$room/appwalk-$$-usb.img"
  if [ -z "$why" ]; then
    good=$((good + 1))
    echo "ok    ${app//_/ }: $what"
  else
    bad+=("$app")
    echo "FAIL  ${app//_/ }: $why"
  fi
done
echo "appwalk: $good of ${#apps[@]} walks went as they should"
[ ${#bad[@]} = 0 ]
