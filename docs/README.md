# docs: guides and design notes

| Document | What it covers |
|---|---|
| [features.md](features.md) | Everything Theos does, app by app |
| [screenshots.md](screenshots.md) | Every screenshot, from the photo editor to the 3D Editor |
| [under-the-hood.md](under-the-hood.md) | The measured figures (memory, size, start-up, cores), every highlight in full, the hardware Theos runs on and how the code is laid out |
| [credits.md](credits.md) | What Theos is built on and where its photos, music, films and books come from |
| [app-plans.md](app-plans.md) | The apps still to come, why, and what each needs |
| [../STATUS.md](../STATUS.md) | Where the project stands: what works, what's waiting for a try on a real computer, what's being done now and what's next |
| [bravo-guide.md](bravo-guide.md) | The guide to writing programs in Bravo: the same text Bravo's Help shows on Theos, with a program to try for each thing and every word of the language |
| [games.md](games.md) | Games made on Theos: the layers under a game studio (the mathematics core's solid bodies, the graphics engine, the game layer, Bravo's `game` and `game3d`), what a studio needs and whether it's there, and the order of work |
| [language.md](language.md) | Bravo, a language for writing Theos apps: simple to read, safe by design, made so it can be compiled as well as C and Rust, and ready for a drag-and-drop builder. What it looks like, its rules, its sub-languages (drawing, figures, keeping things, the clock, sound), apps with a window, what's built and what isn't yet, and how fast |
| [storage-plans.md](storage-plans.md) | Storage and USB still to come: NTFS writing, a mirror for Theos storage, phones, floppies and more, why, and what each needs |
| [real-pc-guide.md](real-pc-guide.md) | Making a USB stick and starting a real PC from it, Secure Boot included |
| [raspberry-pi.md](raspberry-pi.md) | Theos on a Raspberry Pi 4: the stick, what works, how it starts |
| [development.md](development.md) | Building, running and testing in QEMU; boot options; the release hook |
| [sharing-work.md](sharing-work.md) | How a long list of work (the checks, planted mistakes, builds) is spread over the computers there are, by `tools/share.py`; how to lay out a long plan; what goes where |
| [network.md](network.md) | The local network: how Theos reaches the printers in the house and why it can't reach the internet; which cards; what Wi-Fi itself still needs |
| [encryption.md](encryption.md) | Locking things: what was asked for and decided (every part optional, the person chooses, no key that restores everything unless asked for), locked files in Files and the tool that opens them on another computer, the cipher and the passphrase work and why, the locked file laid out byte by byte, the random numbers keys are drawn from, what it doesn't do, and the plan (locked folders, a person's things, the partition, the drive, the security chip, sharing) |
| [3d-graphics.md](3d-graphics.md) | Theos's own 3D graphics core: why it follows Vulkan, what it does, how it's checked, what Vulkan, DirectX and Proton would still need |
| [drawing.md](drawing.md) | How Theos draws: one coordinate system for graphics, maths and the apps, vector layouts (a window drawn sharp at any size), and shapes by distance as what comes after vector graphics |
| [graphics.md](graphics.md) | Graphics drivers, stage by stage: the NVIDIA RTX driver, two screens, sound to monitors |
| [hardware.md](hardware.md) | The processor, motherboard, sensors, all cores, the floating-point unit, memory and sound, laptops, USB, and 64-bit ARM, stage by stage |

`screenshots/` holds the pictures in the README and screenshots.md, taken in QEMU; the other pictures here
illustrate the guides.
