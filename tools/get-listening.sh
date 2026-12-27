#!/usr/bin/env bash
# Get the files Theos listens with, for dictation: two speech networks, each made into
# Theos's own kind of file by tools/listentest/make-listening.py (the numbers at half
# precision, in Theos's layout).
#
#   english.listen    "stt_en_citrinet_256_ls", a speech network of NVIDIA NeMo's Citrinet
#                     family (9.9 million numbers, taught on LibriSpeech: a thousand hours of
#                     books read aloud; CC BY 4.0), from huggingface.co/nvidia. 19.5 MB. It
#                     says whether anything was said; by itself it writes plain words.
#   english-2.listen  "moonshine-tiny", by Useful Sensors (Moonshine AI): 27 million numbers,
#                     taught on some two hundred thousand hours of speech of many kinds (MIT
#                     licence), from huggingface.co/moonshine-ai. 54 MB. It writes the words,
#                     capitals and marks and all.
#   english-2-large.listen  "moonshine-base", the same makers' bigger network: 61 million
#                     numbers, 123 MB. Fewer words wrong, about twice the sums: Theos listens
#                     with it where the computer is quick enough and has the memory, and
#                     with the smaller one elsewhere. (THEOS_LISTEN=tiny leaves it out: an
#                     image made with that set carries the smaller one only.)
#
# Kept in ~/.cache/theos-voices (or the folder given); tools/make-usb.sh puts them in the
# image's voices/ folder, where Theos finds them. Needs curl, and python3 with numpy.
#   tools/get-listening.sh [folder]
set -euo pipefail
cd "$(dirname "$0")/.."
out=${1:-${THEOS_VOICES:-$HOME/.cache/theos-voices}}
mkdir -p "$out"
first=stt_en_citrinet_256_ls
case "${THEOS_LISTEN:-both}" in
  tiny) large=no ;;
  both) large=yes ;;
  *) echo "get-listening.sh: THEOS_LISTEN is both (as it is left alone) or tiny" >&2; exit 1 ;;
esac
have_first=no
have_second=no
have_large=no
if [ -s "$out/english.listen" ] && grep -qs "$first" "$out/CREDITS.txt"; then have_first=yes; fi
if [ -s "$out/english-2.listen" ] && grep -qs '"moonshine-tiny"' "$out/CREDITS.txt"; then have_second=yes; fi
if [ $large = no ] || { [ -s "$out/english-2-large.listen" ] && grep -qs '"moonshine-base"' "$out/CREDITS.txt"; }; then have_large=yes; fi
if [ $have_first = yes ] && [ $have_second = yes ] && [ $have_large = yes ]; then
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

if [ $have_first = no ]; then
  curl -sfL --retry 3 -o "$tmp/model.nemo" "https://huggingface.co/nvidia/$first/resolve/main/$first.nemo"
  [ "$(stat -c %s "$tmp/model.nemo")" -gt 30000000 ] || { echo "get-listening.sh: the first network's download is too small" >&2; exit 1; }
  mkdir "$tmp/model"
  tar -xf "$tmp/model.nemo" -C "$tmp/model"
  "$py" -I tools/listentest/make-listening.py "$tmp/model" "$tmp/english.listen" "$first by NVIDIA (NeMo), CC BY 4.0"
  [ "$(stat -c %s "$tmp/english.listen")" -gt 15000000 ] || { echo "get-listening.sh: the first file made is too small" >&2; exit 1; }
  cat >> "$out/CREDITS.txt" <<TXT

english.listen: what Theos listens with, for dictation. Made from "$first"
(https://huggingface.co/nvidia/$first), a Citrinet speech network by NVIDIA (NeMo), trained
on LibriSpeech, under the Creative Commons Attribution 4.0 licence
(https://creativecommons.org/licenses/by/4.0/). Changed for Theos by
tools/listentest/make-listening.py: each layer's normalising is worked into its weights,
and the numbers are kept at half precision, in Theos's own layout. Where "english-2.listen"
is beside it, this one says whether anything was said and that one writes the words.
TXT
  mv "$tmp/english.listen" "$out/"
fi

# A network of the second kind fetched and made into a file: $1 its makers' name for it,
# $2 the file's name here, $3 how big the download must be, $4 how big the file made.
second() {
  local name=$1 file=$2
  rm -rf "$tmp/second"
  mkdir "$tmp/second"
  for f in model.safetensors config.json tokenizer.json; do
    curl -sfL --retry 3 -o "$tmp/second/$f" "https://huggingface.co/moonshine-ai/$name/resolve/main/$f"
  done
  [ "$(stat -c %s "$tmp/second/model.safetensors")" -gt "$3" ] || { echo "get-listening.sh: the download of $name is too small" >&2; exit 1; }
  "$py" -I tools/listentest/make-listening.py "$tmp/second" "$tmp/$file" "$name by Useful Sensors (Moonshine AI), MIT licence"
  [ "$(stat -c %s "$tmp/$file")" -gt "$4" ] || { echo "get-listening.sh: the file made of $name is too small" >&2; exit 1; }
  cat >> "$out/CREDITS.txt" <<TXT

$file: what Theos writes dictation's words with. Made from "$name"
(https://huggingface.co/moonshine-ai/$name), a Moonshine speech network by Useful
Sensors, Inc. (Moonshine AI), under the MIT licence, which follows. Changed for Theos by
tools/listentest/make-listening.py: the numbers are kept at half precision, in Theos's
own layout, with the network's table of word pieces.

    MIT License

    Copyright (c) 2025 Useful Sensors, Inc. (dba Moonshine AI)

    Permission is hereby granted, free of charge, to any person obtaining a copy
    of this software and associated documentation files (the "Software"), to deal
    in the Software without restriction, including without limitation the rights
    to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
    copies of the Software, and to permit persons to whom the Software is
    furnished to do so, subject to the following conditions:

    The above copyright notice and this permission notice shall be included in all
    copies or substantial portions of the Software.

    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
    IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
    FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
    AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
    LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
    OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
    SOFTWARE.
TXT
  mv "$tmp/$file" "$out/"
}

if [ $have_second = no ]; then
  second moonshine-tiny english-2.listen 100000000 50000000
fi
if [ $have_large = no ]; then
  second moonshine-base english-2-large.listen 240000000 120000000
fi
