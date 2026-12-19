#!/usr/bin/env python3
"""The NVIDIA chip's display registers as Linux's nouveau leaves them, saved in the form Theos
saves its own (NVREGS.BIN): to hold, register by register, a monitor nouveau has lit beside
the same monitor Theos hasn't.

Run it on the laptop from a Linux live USB stick (Ubuntu or Fedora: nouveau is what they use
for these chips), with the monitor plugged into the HDMI socket and showing the desktop:

    sudo python3 nvdump.py

It writes NVREGS-LINUX.BIN beside itself (on the Theos stick, if it's run from there), and
says what it found. It only reads the chip's registers, through the file Linux gives for
them; it writes nothing to the chip.

The ranges are Theos's own (src/nvidia/optimus.rs, SNAPSHOT): keep the two lists the same.
"""

import glob
import mmap
import os
import struct
import sys

SNAPSHOT = [
    (0x000000, 0xa0), (0x001700, 0x10), (0x00e000, 0x200), (0x022400, 0x80), (0x088000, 0x40),
    (0x100c00, 0x40), (0x10f200, 0x40), (0x137000, 0x80), (0x610000, 0x100), (0x610200, 0x40),
    (0x610780, 0xc0), (0x610a80, 0x40), (0x610400, 0xe0), (0x610b80, 0x120), (0x640000, 0x2),
    (0x614000, 0x80), (0x614100, 0x40), (0x614900, 0x40), (0x61a000, 0x40), (0x61c000, 0x800),
    (0x614200, 0x40), (0x615b00, 0x40), (0x610300, 0x40), (0x611000, 0x100), (0x614a00, 0x40),
    (0x616000, 0x80), (0x619400, 0x40),
]


def chip():
    """The NVIDIA display chip's place in /sys, or None."""
    for dev in sorted(glob.glob("/sys/bus/pci/devices/*")):
        try:
            vendor = open(os.path.join(dev, "vendor")).read().strip()
            kind = open(os.path.join(dev, "class")).read().strip()
        except OSError:
            continue
        if vendor == "0x10de" and kind.startswith("0x03"):
            return dev
    return None


def main():
    dev = chip()
    if dev is None:
        sys.exit("No NVIDIA graphics chip was found.")
    driver = os.path.basename(os.path.realpath(os.path.join(dev, "driver"))) if os.path.exists(os.path.join(dev, "driver")) else "none"
    print(f"NVIDIA chip at {os.path.basename(dev)}, driver: {driver}")
    if driver != "nouveau":
        print("(This is for nouveau: with another driver the registers mean something else.)")
    try:
        f = os.open(os.path.join(dev, "resource0"), os.O_RDONLY | os.O_SYNC)
    except PermissionError:
        sys.exit("Run it with sudo: the chip's registers can only be read by root.")
    size = os.fstat(f).st_size
    regs = mmap.mmap(f, size, mmap.MAP_SHARED, mmap.PROT_READ)
    # (Read as 32-bit words, one at a time, as the chip wants them read.)
    words = memoryview(regs).cast("I")
    boot = words[0]
    if boot == 0xFFFFFFFF:
        sys.exit("The chip is switched off (its registers read all ones): plug the monitor in and show the desktop on it first.")
    out = bytearray()
    for start, count in SNAPSHOT:
        out += struct.pack("<II", start, count)
        for k in range(count):
            at = start + k * 4
            out += struct.pack("<I", words[at // 4] if at + 4 <= size else 0xFFFFFFFF)
    here = os.path.dirname(os.path.abspath(sys.argv[0]))
    path = os.path.join(here, "NVREGS-LINUX.BIN")
    with open(path, "wb") as w:
        w.write(out)
    print(f"Chip {boot:#010x}; {len(out)} bytes of registers written to {path}")
    print("Bring that file back with the Theos stick.")


if __name__ == "__main__":
    main()
