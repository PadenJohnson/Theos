# Theos on a Raspberry Pi 4 or 5

Theos also runs on 64-bit ARM computers, starting with the **Raspberry Pi 4 Model B**
and the **Pi 400** (any amount of memory), and now the **Raspberry Pi 5** (new; 2 GB of memory
is plenty: the whole desktop runs in 256 MB). The same stick starts either. It's the same Theos as on a PC: the same desktop,
apps, photo library and settings, built for the Pi's processor (Cortex-A72, with its NEON vector
unit) instead of a PC's.

This is new. It runs in QEMU's ARM machine and is checked there every time the code changes,
but **it hasn't been tried on a real Pi yet**: please try it and keep the log (below).

## What you need

- A Raspberry Pi 4 Model B or Pi 400, its power supply, a screen on the **HDMI port next to the
  power socket** (HDMI 0), and a **USB keyboard and mouse**.
- A USB stick (any size; 8 GB or more leaves room for photos). An SD card can start Theos too,
  but Theos can't read or write SD cards yet, so photos and settings need the USB stick.
- A Pi whose boot loader (EEPROM) can start from USB: every Pi 4 sold since late 2020 can.
  Older ones: start Raspberry Pi OS once and run `sudo rpi-eeprom-update -a`, or use
  Raspberry Pi Imager's "Bootloader > USB Boot" image.

## Getting started

1. Download **`theos-pi.img.xz`** from the
   [latest release](https://github.com/PadenJohnson/Theos/releases/tag/latest).
2. Write it to the USB stick with [Raspberry Pi Imager](https://www.raspberrypi.com/software/)
   ("Choose OS" > "Use custom") or [balenaEtcher](https://etcher.balena.io). This erases the
   stick.
3. Take any SD card out of the Pi, plug in the stick, the keyboard and mouse, and turn the Pi on.

First a rainbow square (the Pi's boot loader), then the Raspberry Pi logo (its UEFI firmware),
then Theos's boot screen and the desktop. The first start makes Theos storage on the rest of the
stick, as on a PC.

The **clock**: a Pi 4 has no clock that runs while it's off. Theos starts from the time the
firmware remembers (roughly when it last ran), so set the time in Settings after starting.

## What works and what doesn't yet

| | |
|---|---|
| Desktop and apps | Everything, as on a PC: photos, documents, videos, music, books, the encyclopedia, games |
| Processor | All 4 cores, the NEON vector unit |
| Screen | The firmware's picture on HDMI 0, at the resolution it chose |
| USB | The Pi's USB 3 controller (VIA VL805): keyboards, mice, sticks, drives, phones, printers, USB sound devices |
| Sound | Through a USB sound device or headset only (not HDMI or the headphone jack yet) |
| Turning off and restarting | Yes (the firmware's PSCI calls) |
| Sleep | The screen goes dark and the cores rest; no deep sleep |
| Memory | Up to 3 GB (the firmware's limit: the Pi 4's USB controller can't reach memory above it) |
| SD card | New, not yet tried on a Pi: the SD card slot (EMMC2, a standard SD host controller at 0xFE340000, its clock asked of the firmware's mailbox). A card in at start is the Pi's own disk, where Theos storage can be set up; else the slot takes cards like a card reader |
| Microphones, cameras | USB ones (headsets, USB microphones, webcams): the Voice Recorder and Camera |
| Wi-Fi, Bluetooth, Ethernet, GPIO | No (and no network, on purpose; the Pi's own Bluetooth isn't on USB) |
| Raspberry Pi 5 | New, untried on a real one (see below) |

### The Raspberry Pi 5

The Pi 5 is built differently from the Pi 4: its USB, Ethernet and GPIO are on a chip of their
own (RP1) behind the processor's PCI Express, its SD slot is another controller at another
address, and its UEFI firmware is another community project
([worproject/rpi5-uefi](https://github.com/worproject/rpi5-uefi) v0.3; the last release, March
2024). The Pi stick carries both firmwares: `config.txt` has a `[pi4]` and a `[pi5]` section,
and each Pi reads its own (the Pi 5's firmware is `RPI5_EFI.fd`, with its device tree
`bcm2712-rpi-5-b.dtb`; its start files are in its EEPROM).

What Theos does on a Pi 5 (written from the firmware's own sources; **not yet tried on a real
Pi 5**):

| | |
|---|---|
| Processor | The 4 Cortex-A76 cores (from the firmware's tables, as on the Pi 4) |
| Screen | The firmware's picture on HDMI, as on the Pi 4 |
| USB | RP1's two USB 3 controllers (all four ports): found where the firmware's tables say RP1 is (checked by RP1's chip ID), started as memory-mapped xHCI controllers, their memory uncached (they don't see the processor's caches). The same driver started that way works in QEMU (boot option `testmmioxhci=`) |
| SD card | The microSD slot (BCM2712's SDIO1 at 0x10_00FF_F000, its clock taken as 200 MHz) |
| Memory | All of it (a 2 GB Pi 5: about 2 GB for Theos) |
| PCI Express, NVMe HATs | Not yet: the firmware's table shows the Broadcom controllers' one-device window, not the standard layout, so Theos leaves PCI Express alone on a Pi 5 |
| Ethernet, Wi-Fi, Bluetooth, GPIO, fan, HDMI sound | No (the firmware doesn't hand most of them over either) |

To start Theos on a Pi 5: write `theos-pi.img.xz` to a USB stick as above, take out the SD card,
and turn the Pi 5 on. Its EEPROM must be recent enough to start from USB (any Pi 5 sold since
2024 is; else `sudo rpi-eeprom-update -a` in Raspberry Pi OS). A 2 GB Pi 5 is fine. If the
desktop appears, please keep the log (F12, then S) and say whether the USB ports and the SD card
work; if it stops, a photo of the screen helps.

## If it doesn't start

- **Only the rainbow square**: the boot loader didn't find the stick. Update the EEPROM (above),
  or try another USB port or stick.
- **The Raspberry Pi logo, then nothing**: press Esc at the logo for the firmware's settings;
  under Device Manager > Raspberry Pi Configuration > Advanced Settings, "System Table
  Selection" must be **ACPI** (or ACPI + Devicetree), and "Limit RAM to 3 GB" on (both are the
  defaults).
- **Theos's log**: Theos writes its log to the Pi's serial port (GPIO 14 and 15, pins 8 and 10,
  115200 baud) from the start, through a USB serial adapter. Once the desktop is up, F12 shows
  it and S saves it to the stick (THEOSLOG.TXT on THEOSBOOT).

## How it works

- **Starting**: the Pi's boot loader reads the stick's MBR (which lists the boot partition as an
  EFI one, type 0xEF), loads the UEFI firmware from it ([github.com/pftf/RPi4](https://github.com/pftf/RPi4),
  EDK2 built for the Pi 4: `RPI_EFI.fd`, with the Pi's own `start4.elf` and `config.txt`), which
  starts Theos's boot loader (`EFI/BOOT/BOOTAA64.EFI`), which starts Theos's ARM kernel (`boot/kernel`). The
  disk is otherwise GPT, like the PC stick, so Theos adds its storage partition the same way.
- **What Theos learns from the firmware**: its ACPI tables say where the interrupt controller
  (GIC-400), the serial port and the cores are, and how to turn off (PSCI). The firmware's own
  tables (named `RPI4XHCI`) say it's a Pi 4.
- **USB**: the VL805 USB controller sits on the Pi's single PCI Express lane, whose configuration
  space isn't the standard memory-mapped kind: Theos reaches it through the controller's own
  registers (as Linux's `pcie-brcmstb` does), then the usual xHCI driver takes over.
- **Caches**: on the Pi 4 the USB controller and the display don't see the processor's caches,
  so Theos uses its DMA buffers and the screen through uncached views of them.

More detail, stage by stage: [hardware.md](hardware.md#64-bit-arm-and-the-raspberry-pi-4-2026-12-01).
Building the Pi image yourself: `tools/make-usb.sh --pi` (see [development.md](development.md)).
