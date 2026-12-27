#!/usr/bin/env bash
# Get the file Theos listens with, for dictation: "stt_en_citrinet_256_ls", a speech network
# of NVIDIA NeMo's Citrinet family (English, 9.9 million numbers, trained on LibriSpeech;
# CC BY 4.0), from huggingface.co/nvidia/stt_en_citrinet_256_ls, made into Theos's own kind
# of file by tools/listentest/make-listening.py (each layer's normalising worked into its
# weights, the numbers at half precision: 19.5 MB). Kept in ~/.cache/theos-voices (or the
# folder given); tools/make-usb.sh puts it in the image's voices/ folder, where Theos finds
# it. Needs curl, and python3 with numpy.
#   tools/get-listening.sh [folder]
set -euo pipefail
cd "$(dirname "$0")/.."
out=${1:-${THEOS_VOICES:-$HOME/.cache/theos-voices}}
model=stt_en_citrinet_256_ls
url=https://huggingface.co/nvidia/$model/resolve/main/$model.nemo
mkdir -p "$out"
if [ -s "$out/english.listen" ] && grep -qs "$model" "$out/CREDITS.txt"; then
  exit 0
fi
# (A python with numpy: the voice's own, this computer's, or one made here.)
py=python3
if [ -x "$out/venv/bin/python" ] && "$out/venv/bin/python" -I -c 'import numpy' 2>/dev/null; then
  py=$out/venv/bin/python
elif ! python3 -I -c 'import numpy' 2>/dev/null; then
  python3 -m venv "$out/venv"
  "$out/venv/bin/pip" install -q numpy
  py=$out/venv/bin/python
fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -sfL --retry 3 -o "$tmp/model.nemo" "$url"
[ "$(stat -c %s "$tmp/model.nemo")" -gt 30000000 ] || { echo "get-listening.sh: the network's download is too small" >&2; exit 1; }
mkdir "$tmp/model"
tar -xf "$tmp/model.nemo" -C "$tmp/model"
"$py" -I tools/listentest/make-listening.py "$tmp/model" "$tmp/english.listen" "$model by NVIDIA (NeMo), CC BY 4.0"
[ "$(stat -c %s "$tmp/english.listen")" -gt 15000000 ] || { echo "get-listening.sh: the file made is too small" >&2; exit 1; }
cat >> "$out/CREDITS.txt" <<TXT

english.listen: what Theos listens with, for dictation. Made from "$model"
(https://huggingface.co/nvidia/$model), a Citrinet speech network by NVIDIA (NeMo), trained
on LibriSpeech, under the Creative Commons Attribution 4.0 licence
(https://creativecommons.org/licenses/by/4.0/). Changed for Theos by
tools/listentest/make-listening.py: each layer's normalising is worked into its weights,
and the numbers are kept at half precision, in Theos's own layout. Theos listens with the
first "*.listen" file in this folder.
TXT
mv "$tmp/english.listen" "$out/"
