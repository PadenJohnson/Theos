#!/usr/bin/env bash
# Download the Raspberry Pi 4's UEFI firmware (github.com/pftf/RPi4: the EDK2 firmware built for
# the Pi 4, Pi 400 and Compute Module 4, with the Raspberry Pi's own start files) into
# ~/.cache/theos-pi/, once. tools/make-usb.sh --pi puts it at the top of the Pi stick: the Pi's
# boot ROM starts it, it starts Theos's boot loader (EFI/BOOT/BOOTAA64.EFI), which starts Theos.
#
# Usage: tools/get-pi-firmware.sh        prints the folder with the firmware's files
#        tools/get-pi-firmware.sh --pi5  the same for the Raspberry Pi 5's UEFI firmware
#                                        (github.com/worproject/rpi5-uefi: RPI_EFI.fd and the
#                                        Pi 5's device tree; its start files are in its EEPROM)
set -euo pipefail

if [ "${1:-}" = --pi5 ]; then
  version=v0.3
  sha256=2337df318845448ebcc8a6a587d15dccec44b54c665ece21250d2f6170732724
  cache=$HOME/.cache/theos-pi
  dir=$cache/RPi5_UEFI_Release_$version
  if [ ! -f "$dir/RPI_EFI.fd" ]; then
    mkdir -p "$cache"
    zip=$cache/RPi5_UEFI_Release_$version.zip
    if [ ! -f "$zip" ] || ! echo "$sha256  $zip" | sha256sum -c --status; then
      echo "Downloading the Raspberry Pi 5 UEFI firmware $version..." >&2
      curl -fsSL -o "$zip.part" "https://github.com/worproject/rpi5-uefi/releases/download/$version/RPi5_UEFI_Release_$version.zip"
      mv "$zip.part" "$zip"
    fi
    echo "$sha256  $zip" | sha256sum -c --status || { echo "get-pi-firmware.sh: $zip isn't the expected file (checksum)" >&2; exit 1; }
    rm -rf "$dir.part" && mkdir -p "$dir.part"
    (cd "$dir.part" && unzip -q "$zip")
    mv "$dir.part" "$dir"
  fi
  echo "$dir"
  exit 0
fi

version=v1.53
sha256=ca9973e2a7a546b3df871cfb7382e656829114b6dfa424f40dc67cc90a217d88
cache=$HOME/.cache/theos-pi
dir=$cache/RPi4_UEFI_Firmware_$version

if [ ! -f "$dir/RPI_EFI.fd" ]; then
  mkdir -p "$cache"
  zip=$cache/RPi4_UEFI_Firmware_$version.zip
  if [ ! -f "$zip" ] || ! echo "$sha256  $zip" | sha256sum -c --status; then
    echo "Downloading the Raspberry Pi 4 UEFI firmware $version..." >&2
    curl -fsSL -o "$zip.part" "https://github.com/pftf/RPi4/releases/download/$version/RPi4_UEFI_Firmware_$version.zip"
    mv "$zip.part" "$zip"
  fi
  echo "$sha256  $zip" | sha256sum -c --status || { echo "get-pi-firmware.sh: $zip isn't the expected file (checksum)" >&2; exit 1; }
  rm -rf "$dir.part" && mkdir -p "$dir.part"
  (cd "$dir.part" && unzip -q "$zip")
  rm -f "$dir.part/Readme.md"   # the firmware's own notes (not needed on the stick)
  mv "$dir.part" "$dir"
fi
echo "$dir"
