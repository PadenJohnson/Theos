#!/usr/bin/env bash
# Start Theos's boot loader in the virtual machine under a firmware with old computers' faults
# (src/main.rs says which there are), and say how far it got.
#   tools/oldfirmware/try.sh <loader.efi> <signed kernel> <name> [fault...]
# E.g. tools/oldfirmware/try.sh loader/target/x86_64-unknown-uefi/release/theosboot.efi \
#        dist/theos-usb/kernel types types
# What's shown on the screen is kept as <name>.png and the log as <name>.log in OUT (default
# test-out/oldfirmware); WORDS is added to the kernel's command line, SECS is how long it may
# take (default 150), MEM the memory (default 1G; 4G with the fault "high").
set -euo pipefail
cd "$(dirname "$0")/../.."
loader=$1 kernel=$2 name=$3; shift 3
faults="$*"
out=${OUT:-test-out/oldfirmware}; mkdir -p "$out"
mem=${MEM:-1G}; case " $faults " in *" high "*) mem=${MEM:-4G};; esac
(cd tools/oldfirmware && cargo build -q --release --target x86_64-unknown-uefi)
host=$(rustc -vV | sed -n 's/^host: //p')
(cd tools/mkimg && cargo build -q --release --target "$host")
s=$(mktemp -d "${TMPDIR:-/dev/shm}/oldfirmware.XXXXXX"); trap 'rm -rf "$s"' EXIT
mkdir -p "$s/stage/EFI/BOOT" "$s/stage/boot"
cp tools/oldfirmware/target/x86_64-unknown-uefi/release/oldfirmware.efi "$s/stage/EFI/BOOT/BOOTX64.EFI"
cp "$loader" "$s/stage/EFI/BOOT/LOADER.EFI"
cp "$kernel" "$s/stage/boot/kernel"
[ -z "${LASTGOOD:-}" ] || cp "$LASTGOOD" "$s/stage/boot/lastgood"
printf 'good\r\n' > "$s/stage/boot/starts.txt"
[ -z "${TRACE:-}" ] || head -c 4096 /dev/zero | tr '\0' ' ' > "$s/stage/boot/loader.txt"
printf '/Theos\n    path: boot():/boot/kernel\n    cmdline: %s\n' "${WORDS:-}" > "$s/stage/boot/theos.conf"
printf '%s\n' "${faults:-none}" > "$s/stage/faults.txt"
tools/mkimg/target/"$host"/release/mkimg usbimg "$s/stick.img" "$s/stage" 192 > /dev/null
rm -rf "$s/stage"
share=$(dirname "$(readlink -f "$(command -v qemu-system-x86_64)")")/../share/qemu
first() { for f in "$@"; do [ -f "$f" ] && { echo "$f"; return; }; done; }
code=${OVMF_CODE:-$(first /usr/share/OVMF/OVMF_CODE_4M.fd "$share/edk2-x86_64-code.fd")}
vars=${OVMF_VARS:-$(first /usr/share/OVMF/OVMF_VARS_4M.fd "$share/edk2-i386-vars.fd")}
cp "$vars" "$s/vars.fd"
log=$out/$name.log; rm -f "$log" "$out/$name.png"
qemu-system-x86_64 -machine q35 -m "$mem" -vga std -display none -serial file:"$log" \
  -drive if=pflash,format=raw,unit=0,readonly=on,file="$code" -drive if=pflash,format=raw,unit=1,file="$s/vars.fd" \
  -device qemu-xhci -drive if=none,id=stick,format=raw,file="$s/stick.img" -device usb-storage,drive=stick \
  -monitor unix:"$s/monitor",server,nowait -no-reboot &
pid=$!
ask() { python3 -c 'import socket,sys,time
s=socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); time.sleep(.3); s.sendall((sys.argv[2]+"\n").encode()); time.sleep(float(sys.argv[3])); s.close()' "$s/monitor" "$1" "${2:-1}"; }
until_=${UNTIL:-desktop ready}
for ((i = 0; i < ${SECS:-150}; i++)); do
  sleep 1
  kill -0 $pid 2>/dev/null || break
  if grep -a -q "$until_\|it never comes back\|the loader came back" "$log" 2>/dev/null; then break; fi
done
sleep 3
ask "screendump $s/shot.ppm" 3 || true
if [ -n "${KEEPTRACE:-}" ]; then ask "quit" 1 || true; fi
kill $pid 2>/dev/null || true; wait $pid 2>/dev/null || true
[ ! -s "$s/shot.ppm" ] || python3 - "$s/shot.ppm" "$out/$name.png" <<'P' || true
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert('RGB')
lit = sum(1 for p in im.resize((160, 100)).getdata() if max(p) > 24)
print("screen: %dx%d, %d%% of it lit" % (im.size + (lit * 100 // 16000,)))
im.save(sys.argv[2])
P
grep -a "oldfirmware:" "$log" || true
if grep -a -q "theos: kernel entered" "$log"; then echo "$name: Theos's kernel was entered$(grep -a -q "desktop ready" "$log" && echo ", and its desktop reached")"; else echo "$name: Theos's kernel was NOT entered"; fi
[ -z "${KEEPTRACE:-}" ] || cp "$s/stick.img" "$KEEPTRACE"
