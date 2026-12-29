# Graphics cards in Theos: where things stand and the plan

## Today

Theos uses every PC's graphics through the picture the firmware (UEFI) sets up at start-up:
a framebuffer in the card's memory that Theos draws into. That works on every Intel, AMD and
NVIDIA card, with no driver, but the card's own features aren't used.

What Theos already does to use the card well:

- **Recognises the card** (`src/gpu.rs`): vendor, model family and year from the PCI device
  number, and which card shows the screen. Shown in Settings (Display and About) and in the
  log (`gpu: ...`).
- **Write-combining** for the screen memory, so writes to the card go out in bursts (the boot
  loader maps it so; the log line `display: framebuffer memory is cached "WC"` confirms it).
- **Sends only what changed** (`src/screen.rs`): Theos keeps the last picture and writes only
  the changed part of each changed row to the card. Typing in Writer sends about 6% of what
  copying the whole screen each time would (the log reports it once a minute:
  `display: sent ... pixels (..%)`).
- **Instant resolution changes**: on virtual machines' cards (QEMU, VirtualBox, Bochs) Theos's
  own driver switches modes; on other cards lower resolutions are scaled up smoothly by Theos
  (see `src/display.rs`).

## Every maker's chips: where each stands, and the order (2026-12-23)

Asked for on 23 December 2026: graphics chips used for all they can do, from every maker
and of every generation, with the laptops in mind whose processor and graphics are one
chip. (NVIDIA's "RTX Spark" laptops, with its N1X chip, came out in 2026; every Intel and
AMD laptop chip, Qualcomm's and Apple's are of that kind too.)

**What a graphics chip can do for Theos**, in the order a person would notice it:

1. The picture at each screen's own size and rate, on every screen plugged in, with its
   brightness, and back again after sleep.
2. The desktop put together by the chip: windows as layers, nothing torn, each picture in
   step with the screen.
3. Films decoded by the chip.
4. 3D: Theos's own scenes and games, and one day other people's.

**Where each maker's chips stand today.** Every chip gives Theos the picture the firmware
set up, which the processor draws into: that's where "nothing more" below starts from.
Since this date Theos says the same of the chip it finds, in the log (`gpu: ...: Theos
... In the way of more: ...`) and in Settings > Display (`gpu::standing`).

| Chips | What Theos does with them | In the way of more |
|---|---|---|
| **Intel** Sandy Bridge (2011) | The chip puts the desktop on the screen; a second monitor | Its 3D engine's states, which differ from Ivy Bridge's |
| **Intel** Ivy Bridge (2012) | All four begun: the desktop by the chip, H.264 films, 3D scenes (5.6 ms a picture on the E6530), films on a plane of their own; a second monitor | A scene's own shaders are still the processor's |
| **Intel** Haswell to Comet Lake (2013 to 2019) | A second monitor (not tried on a real one) | Their engines' states, from Intel's public manuals; no firmware of Intel's needed |
| **Intel** Ice Lake to Raptor Lake (2019 to 2023) | Nothing more | A driver, from the manuals; no firmware needed |
| **Intel** Meteor Lake on, and Arc cards (2022 on) | Nothing more | A driver, and Intel's own firmware for the engines (GuC) |
| **AMD**, every Radeon since 2012, every Ryzen laptop, the Steam Deck | Nothing more | A driver, and AMD's own files for each of the chip's engines |
| **NVIDIA** to 2013 (Tesla, Fermi, Kepler) | Nothing more (the E6530's second chip is one: its HDMI socket is being worked on) | A driver; no firmware of NVIDIA's needed |
| **NVIDIA** Maxwell, Pascal (2014 to 2017) | Theos reads the card and its monitors, and can light a second one (not tried) | NVIDIA's signed firmware for 3D |
| **NVIDIA** Turing, Ampere (RTX 20 and 30) | A second monitor over DisplayPort (works on an RTX 3080); HDMI, and RTX 20 cards, not tried | NVIDIA's firmware (GSP), which does nearly everything else |
| **NVIDIA** Ada, Blackwell (RTX 40 and 50) | Nothing more | GSP, even for the screen |
| **NVIDIA** N1X (the RTX Spark laptops) | Nothing: Theos hasn't started on one | See below |
| **Raspberry Pi** 4 and 5 (Broadcom's VideoCore) | Nothing more (Theos runs there) | A driver; it's small, and openly known |
| **Qualcomm**'s, **Apple**'s, Arm's Mali | Nothing: Theos doesn't start on those computers | The computers themselves first |
| **Virtual machines**: QEMU's and VirtualBox's plain cards | Theos's own driver changes the picture's size | Nothing: they do no more |
| **Virtual machines**: virtio-gpu, VMware | Nothing more | A driver (it can copy, and draw 3D) |

**The RTX Spark laptops** (read on 23 December in a list people keep of them, last gone
over on 17 October 2026: not NVIDIA's own word). One chip with twenty Arm cores and a
graphics part of the RTX 50 kind, sharing the computer's memory; sold with Windows; the
ASUS ProArt P14, Dell XPS 16 and Microsoft's Surface Laptop Ultra are named. Linux runs on
two of them with changes most of which aren't in Linux itself yet (the keyboard's
controller, USB4, sound, power). The graphics part is driven through NVIDIA's own
firmware, as its sibling in NVIDIA's small "Spark" desktop is; the open driver has shown a
picture and 3D on that sibling. For Theos: its ARM kernel starts by UEFI, as these laptops
do, so it may show a desktop through the firmware's picture; whether the keyboard, the
pad and the drive answer isn't known. Beyond that it's the NVIDIA road below.

**What stands between Theos and all of them**, plainly:

- Each family is a driver of its own: its memory, the way it's given work, the form of its
  states. For 3D each also needs a compiler from a shader to that chip's instructions.
- The makers' own firmware. NVIDIA's since 2014, AMD's always, Intel's since 2022 do
  nothing by the chip without files only the maker can make. They may be passed on with
  Theos. **Decided on 23 December: Theos carries them**, as it carries the Wi-Fi's and
  Bluetooth's: beside Theos, loaded only for the chip that needs them, and named in
  Settings so it's plain what isn't Theos's own.
- No test machine can stand in for these chips (virtio-gpu aside). Each is built against a
  player of the chip's commands written from what's published about it, as Ivy Bridge's
  was, then tried on a real one by its log. The real ones at hand: the E6530 (Intel Ivy
  Bridge and an NVIDIA Fermi), an RTX 3080 PC, a Steam Deck (AMD), and a Raspberry Pi 4.

**The order** (the first decided on 23 December, the rest as I'd take them):

1. **The part every maker's driver needs.** Shaders written in Bravo, compiled for each
   chip; and one way in for every chip under the 3D core (what `g3d::chip` is for Ivy
   Bridge, grown to memory, pictures, programs and draws). Every backend is held to the
   processor's picture pixel for pixel, which is the one thing here that can be checked
   without the chip. The processor itself is the first backend.
   **The first stage is done** (23 December, afternoon; docs/development.md, "Shaders written
   in Bravo, drawn by the processor"; docs/language.md, "shade, and shaders"):
   - a shader is an ordinary Bravo program with a `corner` and a `colour`, and the maths
     of space it needs is a file of Bravo (`src/g3d/shaders/space.bravo`);
   - it's made into a row of plain sums on 32-bit numbers (`src/bravo/shade.rs`): 29 kinds
     of instruction, five words each, nothing in them a chip can't do. **This is the form
     a maker's driver is handed**: its code maker turns each instruction into its chip's
     own, and needs no part of Bravo to do it. `Program::read` (`src/g3d/shade.rs`) has
     looked at every word first;
   - the processor works the instructions out, and the 3D core's lit shader written this
     way gives the Rust one's picture bit for bit, on a PC's processor and on an ARM one.
   **The second stage is done for ARM processors** (23 December, late afternoon;
   docs/development.md, "The processor's own code for a shader"): the first code maker,
   and the model for the chips'. It's a Bravo program (`src/g3d/makers/arm64.bravo`)
   that's handed a stage's instructions and gives back the processor's machine code,
   four dots to an instruction; the 3D core runs that in place of working the
   instructions out, with the same bits. The lit shader written in Bravo then takes 0.79
   to 1.35 times the Rust one's time (1.4 to 3.3 before). **A chip's code maker is the
   same kind of program:** instructions in, that chip's code out, written in Bravo, held
   to the processor's picture.
   **And for a PC's processor** (23 December, evening; `src/g3d/makers/x64.bravo`; docs/
   development.md, "A PC's processor's own code for a shader"): the same bits on the
   emulated PC and on a real one (a Core i7-3740QM), where it takes about the Rust
   shader's time on big triangles and 1.5 times it on a finely made ball.
   **Left of the part:** Theos's own shaders made ahead when Theos is built; the other
   shaders; and the way in itself.
2. **Intel further**: Ivy Bridge finished (shaders by the chip, nothing copied back, the
   desktop's windows as layers), then Haswell, then Broadwell to Comet Lake, then Ice
   Lake to Raptor Lake. The most computers for the least in the way.
3. **AMD, from the Steam Deck**: its screen (brightness, a dock's monitor), its engines
   with AMD's files, then shaders for it. One family covers every Radeon since 2012.
4. **NVIDIA through its firmware**, started on the RTX 3080: the road to RTX 20 to 50
   cards and to the Spark laptops' chip. The longest.
5. **The Raspberry Pi's**, and **virtio-gpu** in the test machine, which is the one chip
   that can be tried here every day.
6. **Qualcomm's and Apple's**, when Theos starts on those computers at all.

## Why "a driver for every card" is a long road

The drivers Linux uses for these cards (i915/xe for Intel, amdgpu for AMD, nouveau for
NVIDIA) are each hundreds of thousands to millions of lines, written by teams at the vendors
over many years. Some parts can't be written independently at all: every NVIDIA card since
2018 (Turing and newer) needs NVIDIA's signed firmware (GSP) for anything, and AMD's newest
display hardware runs AMD firmware too. None of these cards can be emulated in QEMU, so each
step has to be tested on a real PC with that card.

So Theos grows support a feature and a card family at a time, starting with what helps most.

## The plan

| Step | Intel built-in | AMD Radeon | NVIDIA GeForce |
|---|---|---|---|
| Recognise the card, efficient framebuffer use | Done | Done | Done |
| **Screen modes** (any resolution and refresh rate, instantly, native, no scaling) | Display engine driver for Skylake (2015) to current, from Intel's public manuals | AtomBIOS mode setting (the card's own scripts), GCN to Vega (2012-2019); RDNA later and harder | Volta/Turing/Ampere/Ada display engine without firmware, as nouveau did: **started** (see below) |
| **Multiple monitors** | Same driver: more pipes and ports | Same, per card | Same, older cards |
| **Faster drawing** (the card copies and fills) | Blitter: **started** (Sandy and Ivy Bridge, see below) | SDMA engine | Older cards' 2D engine |
| **Video decoding** (the card's video engine) | H.264 on Ivy Bridge: **started** (see below) | UVD/VCN | NVDEC (firmware-limited) |
| **Compositing and 3D** (the render engine) | **Started** on Ivy Bridge (see below): scaled and blended rectangles, depth-tested textured triangles, and since 2026-12-15 **whole scenes of the games' and Experiments' 3D stage** (untried on a real chip); a scene's own shaders (water, chrome) stay on the processor (running them on the chip needs a shader compiler) | Same | Same, and firmware-limited |
| **Video on an overlay plane** | **Started** on Ivy Bridge (see below) | - | - |

### The long-term goal: games, natively (Steam later)

Theos is to become a system that runs games itself, Steam's among them, without handing over to
Windows or Linux or running them in a virtual machine (the goal set on 2026-12-13; not started,
and it comes after the family-computer basics). What that will take, roughly in order:

- **3D on the graphics card**: on RTX 20/30 cards, starting NVIDIA's GSP firmware and talking
  to it as nouveau does, then a Vulkan driver (as Mesa's NVK, which meets Vulkan 1.3 on these
  cards). Theos's own 3D core (`src/g3d`) already follows Vulkan's model, so programs written
  for it would move across.
- **Running Linux programs** (Steam's client and most of its games are Linux or Windows
  programs): a loader for them and their shared libraries, the Linux system calls they use,
  and the files and devices they expect; Proton (Wine with DXVK) then runs Windows games.
- **A window system** games talk to (Wayland, with X11 for older games), sound through the
  interface Linux programs use, and gamepads (USB ones already work).
- **The internet**: Steam signs in, downloads and updates over it. Theos can't reach the
  internet today, by design; whether and how it may is still to be decided.

Designs made now try not to block this path. Only the RTX 3080 PC among the test machines could
run modern games (the laptop's chips have no full Vulkan).

Each driver step starts read-only: the driver reads the card's current state and logs it (so
a report from your PC shows what Theos sees, without risk), then takes over mode setting,
with the firmware's picture kept as the fallback if anything fails.

## NVIDIA driver (src/nvidia.rs)

For GeForce cards from the RTX 20 series on (Volta/Turing/Ampere/Ada "nvdisplay" engine),
following the open nouveau driver's display code (MIT licence). The display engine works
without NVIDIA's signed firmware, so screen modes and several monitors are possible; 3D isn't.

1. **Stage 1: read only (done).** Chip, video memory, the display engine's heads, outputs and
   windows, what each head shows and through which output, and from the VBIOS tables every
   connector and whether a monitor is plugged in. Logged as `nvidia: ...`; F12 then S saves
   the log, the VBIOS (NVVBIOS.ROM) and a display register snapshot (NVREGS.BIN) to the stick.
   Boot option `nonvidia` turns it off.
2. **Stage 2: talk to monitors (done).** DisplayPort AUX: each
   monitor's DisplayPort capabilities (DPCD) and EDID (its name and modes), without changing
   the picture. HDMI (DDC over I2C) comes later.
3. **Stage 3: take over the display.** Set up the display engine's memory, core and
   window channels, and light another head and output, while the firmware's picture keeps
   running.
   - 3a (done): find the firmware's picture in video memory (its context DMA in the display
     engine's object table) and save the memory around BAR1's page tables, to place a second
     picture.
   - 3b (on request: F12, then T): start the core channel with a command buffer in system
     memory, run one command that changes nothing, stop it, and put every register back.
     First try on the RTX 3080: the channel started (state 0xb) but never fetched the
     command (state 0xc, GET 0): the firmware leaves PCI bus mastering off, so the card
     couldn't read system memory; the test now turns it on for the duration. It also checks
     BAR1's mode (0xb80f40) and compares the picture read through PRAMIN with the CPU's view
     through BAR1, to tell whether BAR1 maps video memory directly.
     Result on the RTX 3080: the channel read Theos's command (with bus mastering on), and
     BAR1 maps video memory directly (the picture read through PRAMIN matched the CPU's view).
   - 3c (on request: F12, then L; `src/nvidia/light.rs`, `src/nvidia/bios.rs`): light a
     DisplayPort monitor the firmware left dark, following nouveau step by step:
     1. pick the monitor (a DP output whose monitor answers on AUX and that no head shows), a
        free head and its first window, and a free output resource (SOR), as nouveau does;
     2. set up the display engine (tu102_disp_init) with Theos's instance memory: an object
        table and a context DMA covering video memory, plus the identity input and output
        LUTs nouveau gives every window and head on these chips. The block of video memory is
        chosen at run time, clear of what the firmware's screen uses, tested through BAR1,
        and written through BAR1;
     3. start the core, window and window-immediate channels;
     4. route the SOR to the connector's pads and train the DisplayPort link: the VBIOS's
        scripts (spread spectrum, the per-rate scripts, after-training), then clock recovery
        and equalisation with the monitor over AUX, most lanes and fastest rate first;
     5. send the output, head mode and window ownership to the core channel and UPDATE, then
        answer the engine's three supervisor requests: the pixel clock (VPLL), the VBIOS's
        output scripts, the DisplayPort stream settings;
     6. draw a test picture 1 MiB into Theos's block (through BAR1, write-combined) and point
        the window at it, one command at a time, so a stall names its command; then the
        head's output LUT, in a core update of its own.
     First try on the RTX 3080 (build fcd01da): the link trained (4 lanes at 5.4 Gbit/s), the
     mode was set (2560x1440 at 60 Hz) and the LG woke up with a signal, but the screen stayed
     black: the window channel stalled 0x50 bytes into its commands, still executing a method.
     The object table apparently never reached video memory: reading it back through the
     PRAMIN window at 256 MiB gave 0xbad0acXX instead of what was written, so the engine had
     nothing to look the picture's handle up in. Video memory is now tested and written
     through BAR1 instead, and the log says where PRAMIN does and doesn't work.
     Second try (build 5cd963f): the firmware locks video memory from 256 MiB to about
     10 GiB (the MMU lock range, 0x1fa82c/0x1fa830) until NVIDIA's own driver unlocks it,
     so reads there give 0xbad0acXX through BAR1 and PRAMIN alike. Theos's block now sits at
     48 MiB, below the lock, and every word read back right. The window channel took all
     its commands, but the engine rejected the window's UPDATE: "invalid state", code 0x2e.
     The register dump shows the firmware runs its own screen with composition bypass and
     no input LUT, while Theos had switched blending and the input LUT on. Now the window
     tries the firmware's way first, then NVIDIA's driver's way (nvkms: opaque blending,
     identity input LUT, the colour conversion stages off), then opaque without the LUT,
     clearing each rejection and logging its code; and the window's position goes in an
     update of its own first.
     Third try (build ac00e8e): **it works.** The firmware's way (composition bypass, no
     input LUT) was taken at once, and the LG showed Theos's test picture: 2560x1440 at
     59.95 Hz on head 1 through output 0, DisplayPort 4 lanes at 5.4 Gbit/s, colours and
     edges right. The first L found the LG asleep (no answer on AUX at all); a plugged-in
     monitor that doesn't answer is now asked again for up to 1.5 seconds.
     The firmware's monitor isn't touched. The VBIOS's scripts run in Theos's port of
     nouveau's script interpreter, which logs every register they write. If a step fails,
     Theos stops the channels, switches the link off and puts the registers back.
4. **Stage 4: more monitors.** Light the other heads and outputs (DisplayPort link training,
   HDMI); the desktop spans them.
   - 4a (done, worked on the RTX 3080): the lit monitor showed the desktop mirrored, scaled
     to fit with its shape kept (Theos's `Screen` sends only what changed, smoothly scaled),
     with a pointer of its own.
   - 4b (done, waiting for a try on the RTX 3080): the second monitor is lit when Theos starts
     (not with "Main screen only", nor with boot option "nolight"; F12 then L still works) and
     the desktop extends across both. The desktop is one canvas around both screens; each
     screen shows its part (`Screen::present_part`), the main one has the dock, the clock,
     messages and new windows, and the pointer only goes where a screen is (it crosses where
     they meet). Windows keep to the monitor they're on when the arrangement changes and
     maximize on it; each screen has its own wallpaper. Settings > Display > Screens: Extend
     (the default), Mirror or Main screen only; the main screen; and where the second monitor
     stands (left, right, above, below) and how the two line up (tops, middles, bottoms, or
     left edges, middles, right edges), set since 28 December 2026 by dragging a screen in
     the page's picture. Boot option "secondtest" makes the right part of
     QEMU's screen play a second monitor that lights 3 seconds after start.
   - 4c (done, waiting for a try): sound to the monitors over DisplayPort (`nvidia/audio.rs`),
     as nouveau switches it on for each monitor the card shows a picture on: DisplayPort audio
     on the head (gv100 `dp_audio`, 0x616560), the head as the sound function's device entry
     (0x616528), "plugged in" and the monitor's ELD, made from its EDID as Linux's
     `drm_edid_to_eld` does (gf119 `hda_hpd` and `hda_eld`, 0x10ec00 and 0x10ec10). The firmware
     switches audio on for its monitor but leaves it no room in the stream (audio symbols 0),
     so those are set from the head's timing and the link (nouveau `nv50_disp_super_2_2_dp`).
     The card's own HDA codec (10de:009a on the RTX 3080) then plays to the pin for the
     output (its number + 4) and the head's device entry, with the converter, channel slots
     and NVIDIA's audio infoframe set as Linux's `nvhdmi` and `hdmi` codec drivers do.
     Settings > Sound lists each monitor that takes sound. First try on the RTX 3080: set up
     without errors for the ASUS VG249 (head 0, output 2: audio symbols 487 and 1896 for
     1920x1080 at 148.5 MHz over 2 lanes at 2.7 Gbit/s), and the card's sound function then
     reported the monitor present with a valid description (ELD).
   - 4d (done, waiting for a try): HDMI and DVI sockets, and RTX 20 / GTX 16 cards
     (Turing). A monitor on an HDMI or DVI socket is found by asking for its EDID over the
     socket's I2C lines, and shown as DVI shows it: no link training, the head's HDMI packets
     off, one TMDS link at up to 340 MHz (165 MHz for a DVI monitor), so full-range colour and
     no sound over HDMI yet. Turing works as Ampere does but for a few registers, all from
     nouveau: the pixel clock's (tu102), the output's clock (gf119), the DisplayPort link
     clock, the VBIOS's BeforeLinkTraining script (one script, not a table by link rate) and
     the window's memory layout bit. RTX 40 cards (Ada) can't follow: nouveau drives their
     display only through NVIDIA's GSP firmware.
   - 4e (done 15 December 2026, waiting for a try): sound over HDMI. A monitor on an HDMI
     socket that says it's HDMI (its EDID's vendor block) and takes sound is listed in
     Settings > Sound like a DisplayPort one, whether the firmware lit it or Theos did.
     Choosing it switches HDMI's own packets on for its head, as nouveau does for an HDMI
     monitor (`nv50_hdmi_enable`): the general control packet, audio clock regeneration,
     the control word with how many sound packets a line's blanking holds (6 at 1080p60),
     and the picture's description (the AVI infoframe: RGB, shown whole, a computer's
     picture with no mode number, so the monitor takes it in full range as it did as DVI;
     the range said outright where the monitor's EDID lets it be). Then the card's sound
     function is told the monitor is there and what it takes, as for DisplayPort. The
     monitor is found by the socket its output is wired to (the VBIOS's table and the
     pads' routing), not by name, so two monitors lit by the firmware each get their own.
     The arithmetic is checked by `tools/nvtest` (5 checks); nothing of it has run on a card.
   - Next: turning the second monitor's signal off with "Main screen only" instead of
     showing black; a monitor plugged in or pulled out while Theos runs; the monitors
     after sleep.

Each stage is tried on a real card before it's switched on by default.

## Intel driver (src/intel.rs): a second monitor on Sandy and Ivy Bridge

The firmware lights the laptop's panel (or one monitor) on pipe A and leaves the other outputs
dark. Since 2026-12-02 Theos lights a monitor on the chipset's HDMI ports (in DVI mode: no
sound yet) or its VGA DAC on pipe B, following i915's `ironlake_crtc_enable`:

1. **Finding it**: the HDMI ports the board has (the "detected" strap in each port register),
   each asked for its EDID over GMBUS (pins 5, 4, 6 for ports B, C, D; 2 for VGA). The mode is
   the EDID's first detailed timing that fits (HDMI up to 225 MHz, VGA 350 MHz, at most four
   FDI lanes), else 1024x768 or 800x600 from its established timings. Hotplug detection is
   switched on, and while there's one screen the main loop looks at the sockets' status (SDEISR)
   every second and asks VGA for an EDID every 4 seconds: a monitor plugged in later is lit
   straight away.
2. **Its picture**: Theos's own memory, put into the GPU's address space through the graphics
   translation table (BAR 0's upper half; uncached entries, after the firmware's picture with
   8 MiB to spare) and written by the processor through the aperture (BAR 2), write-combined.
3. **Lighting**: CPU transcoder B's timings and FDI M/N; the port set up; the FDI PLLs (the
   chipset's receiver from raw clock to pixel clock, then the CPU's transmitter); pipe B's
   palette as a ramp; watermarks for two pipes (the low-power LP1-3 ones off, as i915 does when
   more than one pipe runs on Ivy Bridge; pipe B's WM0 from i915's first method with 2 µs);
   pipe B on; FDI trained by hand (pattern 1 to bit lock, pattern 2 to symbol lock, four swing
   settings tried twice each); the PCH PLL transcoder A doesn't use (dividers searched over
   i915's `ilk_limits_dac` with the 120 MHz reference); transcoder B with the same timings;
   FDI to normal pixels; the port on; plane B (X8R8G8B8, linear) pointed at the picture.
   Pipe B's frame counter must then move; underruns are logged.
4. **Deep sleep**: after the panel is lit again, pipe B is lit again with the same picture.

**HDMI sound** (Sandy and Ivy Bridge, new): a monitor whose EDID (now read with its first
extension block, over GMBUS) describes sound is driven in HDMI mode (not DVI) with audio on,
with an AVI infoframe (transcoder B's data island packets: RGB, the CEA mode number for the usual
TV modes), and its ELD (built from the EDID as for NVIDIA's monitors) goes into the chipset's
audio buffer for transcoder B, marked valid for its port, with the pixel clock for the audio
timestamps (i915's ilk_audio_codec_enable). The chipset's HDMI codec (on the same HD Audio
controller as the speakers) then plays to that port's pin (B 5, C 6, D 7), which Settings >
Sound lists as the monitor.

**Skylake to Comet Lake** (new, gen 9: DDI ports): a monitor that answers over GMBUS on a DDI
port the board has (SFUSE_STRAP) and the firmware left dark is lit on pipe B in DVI mode (no
sound there yet): power well 2 and the port's I/O power, a free display PLL (DPLL1-3) in HDMI
mode with the WRPLL dividers worked out as i915's skl_ddi_hdmi_pll_dividers does (DCO 8.4, 9.0
or 9.6 GHz, the AFE clock five times the pixel clock), the port's clock from it (DPLL_CTRL2),
HDMI's voltage swing in its translation entry 9, transcoder B's timings, TRANS_CLK_SEL and
TRANS_DDI_FUNC_CTL, the pipe, the port's buffer, and plane 1 of pipe B (linear X8R8G8B8, the
picture's pages in the 8-byte GTT entries). The display FIFO (896 DDB blocks) is split: pipe A
keeps the first half (its watermark level 0 trimmed to fit, the others off; armed by rewriting
its surface), pipe B gets the second. DisplayPort monitors (which need link training over AUX)
and Ice Lake and later aren't done yet.

**Haswell and Broadwell** (2026-12-03, gen 7.5 and 8: 2013-2015 laptops and desktops). The
ports are Skylake's (DDI B, C, D with the same straps and GMBUS pins), the pipe, transcoder,
plane and watermark registers are Ivy Bridge's, and the clock is this generation's own.
Following i915 (v6.6): the display power well (0x45404: request bit 31, state bit 30), then
the VGA output register written back to itself as `hsw_power_well_post_enable` does; a free
WRPLL (0x46040 or 0x46060: not enabled, no port's PORT_CLK_SEL pointing at it) fed from the
2700 MHz LCPLL, with dividers from a port of `hsw_ddi_calculate_wrpll` (output 540 MHz x n2 /
(p x r2), the same budgets per pixel clock); PORT_CLK_SEL for the port; HDMI's signal level
in translation entry 9 (i915's default entry for each generation: Haswell 0x00FFFFFF /
0x00040006, Broadwell 0x00FFFFFF / 0x00140006); TRANS_CLK_SEL, the timings, PIPESRC and
(Broadwell) PIPEMISC; TRANS_DDI_FUNC_CTL in DVI mode; the low-power watermarks off, pipe B's
level and its line time (0x45274); the pipe; the port's buffer (keeping its lane-reversal
bit); the plane (X8R8G8B8, no gamma table). Haswell's translation table has 4-byte entries
with its own "uncached" encoding (no cache bits set), Broadwell's 8-byte ones. The divider
calculation was compared with the C original compiled from i915's source for every pixel
clock from 25 to 300 MHz in 1 kHz steps: the same every time (148.5 MHz: r2 20, n2 33, p 6).
**The rest can't be tried in QEMU and hasn't been on a real Haswell or Broadwell PC**: if a
step fails, what was switched on is switched off again (the power well stays on) and the
log's `intel:` lines say where.

If any step fails, everything lit so far is switched off again and the low-power watermarks
are put back; the log (`intel:` lines) says which step and what the registers held. F12 then
L tries again. **Tried on the Latitude E6530 (HD 4000, LVDS panel on pipe A) on 2026-12-03: a
monitor on its VGA socket was lit and the desktop spread onto it.** Its HDMI socket is not
the Intel chip's (see the next section). The HDMI path and the other generations haven't run
on real hardware yet (QEMU has no Intel graphics).

## The Intel chip's own engines (src/intelgt.rs, src/intelvd.rs, src/intelrender.rs)

Besides the display engine, Intel's graphics have engines that take commands from memory: the
blitter (copies and fills rectangles), the video engine ("Quick Sync": decodes H.264, MPEG-2,
VC-1 and JPEG on these chips) and the render engine (3D). Since 2026-12-08 Theos drives them
on **Sandy Bridge and Ivy Bridge** (2011-2012: the Latitude E6530's HD 4000), the
way Linux's i915 driver drives them there (its "legacy ring" submission, MIT licence), the
video engine's commands as Intel's VA-API driver gives them (intel-vaapi-driver, MIT
licence) and the render engine's state as the X driver sets it (xf86-video-intel, MIT
licence).

**What the chip does for Theos, in one place.** Everything the engines may be used for is one
small set, `intelgt::Can`. A start-up test grants its part; an engine that stops (a job that
didn't finish) takes its parts back for good; and whatever would give the chip work asks
`intelgt::can(...)` first and does the work itself otherwise. Settings > Display reads the
same set for its line "The graphics chip", so what it says is what's in use.

| `Can` | Engine | Granted when | Then used for | On a real PC |
|---|---|---|---|---|
| `Copy` | blitter | filled and copied rectangles are right pixel for pixel | (what `Screen` rests on) | worked (E6530) |
| `Screen` | blitter | the firmware's picture is found on a pipe and a strip the blitter copies from it matches the processor's view | the desktop put on the screen at the size it's drawn at | worked (E6530) |
| `Decode` | video engine | six test pictures are the same as Theos's own decoder's | H.264 videos (each one's first 48 pictures decoded both ways) | test passed (E6530); a film not yet |
| `Rects` | render engine | a copy is exact, a blend and an enlargement right to a step or two | the desktop shown at another size than it's drawn at | test passed (E6530); the enlarged desktop itself not yet seen there |
| `Triangles` | render engine | a picture in perspective, depth order and brightness are as worked out by hand | the 3D Viewer's models | test passed (E6530); the 3D Viewer not yet opened there |
| `Scenes` | render engine | a small scene comes out as worked out by hand, a step at a time: two squares in one job, a picture times a coloured light, its highlight, the depths read back where they were drawn and put back, glass over it | the 3D stage's solid things, see-through things and labels (games, Experiments, a Bravo program's 3D view) | **untried** (written 2026-12-15) |
| `Holes` | render engine | a picture's clear part is left out | solid things whose pictures have holes (without it the processor draws those) | **untried** |
| `Marks` | render engine | a shadow in two overlapping pieces darkens each pixel once | the 3D stage's shadows on a table (without it the processor shades tables) | **untried** |

(The overlay plane for videos belongs to the display engine, not to these three: it's tried
on its first frame, see below; it showed a film on the E6530. Sandy Bridge gets `Copy` and
`Screen` only so far.)

**One driver for the three.** An engine is a ring of commands with a status page
(`intelgt::Engine`: `Blit`, `Video`, `Render`), started, given jobs (`run`), waited for
(`wait`) and stopped the same way; what differs is one row each of a table (`KINDS`: where
its registers are, its reset domain and fault register, what it's told to forget before a
job, how long a job may take, and which of the above it does). `intelvd.rs` and
`intelrender.rs` only write each job's commands.

1. **Starting them**: each engine's ring stopped and emptied, its registers reached while the
   chip is held awake (forcewake: Ivy Bridge's multi-threaded register if the firmware
   enabled it, else Sandy Bridge's; held only while Theos reads or writes those registers, so
   the graphics can sleep between jobs: held all the time it would keep the whole package out
   of its deep idle states); its
   status page given (where it writes each finished job's number), the ring started. Their
   memory sits in the upper half of the graphics translation table's range (the firmware's
   picture, the pointer and a second monitor's pictures are near its start), cached in the
   last-level cache the processor and the graphics share, so neither has to flush its caches
   for the other. A job that doesn't finish within its time stops that engine for good: its
   registers (head, tail, ACTHD, IPEHR, INSTDONE, the error and fault registers) go to the
   log, the engine is reset (GDRST), and Theos does that work itself again.
2. **The blitter's test**: two rectangles filled and one copied in memory, every pixel then
   checked; a 4 MiB copy timed (the log gives its MB/s).
3. **The blitter puts the desktop on the screen**: Theos keeps the last picture it sent, to
   send only what changed. Kept in the engines' memory, the changed rows are copied to the
   screen by the blitter as a few rectangles (rows close together make one), so the
   processor no longer writes the graphics memory itself (write-combined writes across the
   chip's memory bridge: the slow part). Only when the firmware's picture is found to be the
   one a pipe's plane shows (linear, 32-bit, the same row length), its table entries aren't
   marked cached (the display engine doesn't read the cache), and a strip of the screen the
   blitter copies matches what the processor reads there. Not when the desktop is scaled
   (bigger text or a lower resolution: the processor scales), nor while the night light warms
   the pixels on the way (where the display engine's colour tables don't do it). Before the
   processor draws on the screen itself (the pointer, the magnifier) it waits for the
   blitter's last copy.
4. **The video engine decodes H.264** (Ivy Bridge; Sandy Bridge's commands differ and aren't
   done): Theos's decoder still reads the parameter sets and slice headers, builds the
   reference lists, marks references and orders the pictures; the engine decodes the
   macroblocks and filters them into its own surfaces (NV12, Y-tiled), which Theos reads
   back into its planes. Its test: a short clip made by Theos's own encoder (160x96, two
   slices a picture, a key frame and five P frames) decoded by the engine and by Theos's
   decoder must give the same pictures, byte for byte, with the chip's swizzling of tiled
   memory as its registers say or else the other way. Then **every video** the engine plays
   is decoded by both for its first 48 pictures: if one picture differs, or the engine fails,
   Theos's own decoder carries straight on from there (it has decoded everything so far), and
   the log says which picture and where. Progressive 8-bit 4:2:0 video (what Theos's decoder
   plays), up to 4096x4096. Videos runs separately, so it asks for this by a call
   (`call::H264`); Theos runs the engine and the check for it and hands back the pictures.

5. **A careful first start** (as for the processor's deep idle states): before the engines
   are started the settings note "being tried", and "working" 20 seconds after the desktop is
   up. A start that hung, or was switched off within those seconds (a screen that looked
   wrong), is found by the next start, which leaves the engines alone from then on and says
   so in the log. Switching off in the ordinary way during the trial counts for nothing. The
   note is about one revision of the engine code (`intelgt::REV`): changed code gets a careful
   first start of its own. Needs Theos storage (somewhere to keep the note); without it the
   engines aren't tried.

What could be checked without the chip was: the decoder's side of the engine's interface
(`tools/videotest accel`: five x264 streams from 640x368 to 1920x1080 with CABAC, B frames in
a pyramid, temporal direct, weighted prediction, several slices a picture and custom scaling
matrices, 432 pictures, decoded through a stand-in engine that checks every reference list
and surface it's given: the same pictures as decoded plainly, and those the same as FFmpeg's;
the streams with custom matrices showed up an old mistake in Theos's decoder, now fixed), and
the blitter's use by the screen (below).

None of this can be tried in QEMU (it has no Intel graphics). Boot option `noengines` leaves
the engines alone; `tryengines` tries them again after a failed trial; `fakeengines` (for
QEMU) has the processor play the blitter, carrying out its commands as the chip would, so the
rest (the desktop kept in the engines' memory, the rectangles, the waiting) can be tried: a
session's screenshots were the same as without it, but for the clock's minute.

**Tried on the Latitude E6530 (Ivy Bridge, HD 4000, 1920x1080) on 2026-12-09, build c2b9d62**:
forcewake by the multi-threaded register; the blitter's rectangles right pixel for pixel, 4
MiB copied in 1.8 ms (2,340 MB/s); the firmware's picture found on pipe A (GPU address 0,
7,680 bytes a row, its table entries uncached: 0xcda00001), the strip the blitter copied the
same as the processor's view, and the desktop put on the screen by the blitter from then on
(a redraw with the Applications menu open: 2 ms, 1 ms of it sending); the video engine's six
test pictures the same as Theos's own decoder's, 109 us a picture, tiled memory not swizzled;
all of it started in 253 ms, and the trial passed. Still to be tried there: a real H.264 film
through the video engine (the stick only had a VP9 one, which that chip's engine can't
decode), deep sleep with the engines, and Sandy Bridge. The log's `intelgt:`, `intelvd:` and
`video:` lines say what each engine did (once a minute also whether the graphics sleep
between jobs), and Settings > Display says what the chip does right now (each part of the
set above that's granted, and the overlay plane once it has shown a video).

## The render engine, compositing, 3D and the overlay plane (2026-12-09)

Written after the blitter and the video engine worked on the E6530 (QEMU has none of it). All
Ivy Bridge only so far.

**Tried on the E6530 on 2026-12-09 (build f737c49)**: the render engine started and both its
tests passed on the real chip at the first try (the copy exact, the blend and the enlargement
right, a 64x64 job in 31 microseconds; the triangles' picture in perspective, depth order and
brightness with nothing off by even one step of 255), and the three engines got through
their trial. What the render engine is then used for wasn't seen in that session: the desktop
was at its own size (the blitter's work) and the 3D Viewer wasn't opened. **The overlay plane
showed a film**: a 1296x1080 one laid in at 1093x910, the plane answering that it had taken
the frame (control word 0x80006004, scaler 0x850f0437). With it the desktop's picture was
redrawn 37 times in ten seconds (1 ms each: the time and the progress bar) where the session
before, without the overlay, redrew it about 230 times (2 ms, and 1 ms sending), and the
package drew 17.3 to 17.8 W during the film where it had drawn 19.2 to 20.6 W.

**The render engine** (`src/intelrender.rs`; `Engine::Render` in `intelgt.rs`). The chip's
third engine runs its 3D pipeline. It's started like the other two, after the settings Linux's
i915 gives Ivy Bridge's render engine first (its workaround lists: the L3 cache's control,
early culling off, explicit translation flushes and the rest). Jobs are flushed and
signalled with PIPE_CONTROL, as i915's gen7_emit_flush_rcs and gen7_emit_breadcrumb_rcs do.
Each job carries its whole state the way the X driver's UXA composite code sets it up for
this chip (xf86-video-intel, MIT licence): every stage but the pixel shader bypassed (corners
arrive in screen coordinates), the surfaces and their binding table, samplers, blending, a
depth buffer for 3D, and as the pixel shader one of that driver's small pre-assembled
programs (kept in `intelrender.rs` with their licence): coordinates plain or divided
through for perspective, the picture fetched, optionally a second picture ("mask") whose
opacity multiplies it, the result written.

- **`rects`**: rectangles of one picture into another at any scale (nearest or bilinear),
  copied or blended by their opacity. **The desktop goes on the screen this way** when it's
  shown at another size than it's drawn at (bigger text: each pixel repeated; a lower
  resolution: smoothly), from the kept picture in the engines' memory: the processor no
  longer scales. (At its own size the blitter still copies; with the night light warming
  pixels on the way, the processor does it all, as before.) This is the first piece of a
  compositor: one layer. Windows as layers of their own, moved and faded by the chip, need
  the desktop to keep each window's picture apart, which it doesn't yet.
- **`triangles`**: corners with a depth and picture coordinates divided through by their
  distance (right in perspective), optionally times a brightness looked up along a ramp
  (the light worked out at the corners), hidden surfaces by a 32-bit depth buffer; corners
  given once and named by number; a second pass over the same depth can add highlights.
  **The 3D Viewer draws models with it**: the light at each corner on the processor (all
  cores), the filling in by the chip; a model that pokes behind the eye or far off the
  picture is drawn by the processor that time. (The Viewer runs separately: it hands Theos
  the corners, the triangles and its picture with `call::RENDER3D`; Theos checks every
  number, keeps the engine's memory for it and hands the picture back.) Theos's other 3D (the games' stage, the
  Experiments, the 3D Editor) uses shaders written in Rust, run for every pixel: the chip
  can't run those, and stays unused there until Theos can turn its shaders into the chip's
  own code.
- **Tests at start-up**: a 64x64 copy that must be exact; half-opaque white over black
  (mid grey, to a step or two); two pixels stretched to a ramp (each sampled column as
  worked out); then triangles: a square in perspective whose picture must land where the
  division says, a nearer square that must win whichever is drawn first, the picture at
  half brightness, and a second pass by numbered corners adding it again. Only what passes
  is granted (`Can::Rects`, `Can::Triangles`; the log: `intelrender: rectangles work`,
  `triangles work`).

### Whole scenes: the 3D stage drawn by the chip (2026-12-15)

The first item of "Graphics and the screen" in [STATUS.md](../STATUS.md)'s to-do (it was the
first of six advances set down on 15 December), begun: **the games' and
Experiments' 3D pictures filled in by the graphics chip**, where there is one Theos draws
with (Ivy Bridge so far). **Untried on a real chip**: it was written and checked on a
Raspberry Pi, against a player of the chip's commands (below). On the E6530 the processor
took 30 to 160 ms to draw an Experiments picture of 1724x917 (the log of 15 December),
nearly all of it filling in triangles, which is the part the chip takes over.

**No shader of Theos's runs on the chip.** A scene is drawn with one of the X driver's
programs, the one for a picture times a coloured mask, right in perspective
(`ps_kernel_maskca_projective`), which that driver uses for text on this chip:
`colour = picture(s, t) x light(u, v)`. The 3D stage's everyday shader works its light out
at the corners (`Matt` in `src/g3d/stage.rs`), so that program is enough:

- **A solid thing** is its picture (or one white pixel) times a row of the *light picture*:
  64 pixels wide, a row for each look in the scene, holding the thing's colour from black
  to full. The light at each corner says how far along the row a pixel looks. The row's
  opacity is the lamp's share of that light, which the stage's lamp shadows go by.
- **Its highlight** is a second pass over the same triangles, where the depth is exactly
  what the first pass left: white times a row from black to white, added.
- **See-through things and labels** are the same, laid over by their opacity or added (a
  lamp's glow), remembering no depth. A thin thing seen from both sides is drawn twice, the
  light worked out for each side.
- **A picture with holes** (a ring, a fence) is tested by the chip: where the result is
  clear nothing is drawn and no depth remembered.
- **A shadow on a table** is the thing flattened along the light, black laid over by the
  shadow's darkness, each pixel once however many of its triangles overlap: the chip's
  stencil buffer holds the number of the shadow that last fell there.

The corners are worked out by the processor on every core as before (`g3d::assemble`: the
vertex stage, clipping, which way a triangle faces); what the chip saves is the filling
in. The stage queues what a scene puts, in the scene's order, and gives it to the chip as
one job (`g3d::chip`); the picture comes back once, at the end.

**What the chip isn't given**, and the processor draws as before: chrome (a mirror of the
room, worked out at every pixel), a scene's own shader (water, a pond, a coat's pattern),
a picture with smaller copies (the Experiments' far ground), and anything drawn straight
onto the picture. When one of those comes in the middle of a scene the picture and its
depths are brought back from the chip first, and go to it again if more for the chip
follows. Each such hand-over is a copy of the picture and of its depths, so a scene made of
plain things gains the most and a scene that is mostly water gains nothing. The stage
measures: a scene with nothing for the chip three pictures running, or whose pictures take
over 45 ms even plain, is drawn by the processor again for a while (longer each time). The
chip's pictures have one sample a pixel (still pictures are smoothed over four as before);
the lamp's shadows and contact shading are still the processor's, from the depths the chip
drew.

**Where it is** (all free of the kernel but the last two, so they're checked on any computer):

| File | What |
|---|---|
| `src/g3d/chip.rs` | What the stage asks of a chip: the queue, the light picture, the pictures given to the chip (once, and again when one has changed), where the latest picture and depths are (processor, chip or both), the four calls a chip gives (`Hooks`) |
| `src/g3d/stage.rs` | `chip_put`, `chip_shadows`, `settle` (bring back what the processor is about to read), `touched`; `use_chip` to keep a stage on the processor |
| `src/g3d/mod.rs` | `assemble`: the vertex stage and assembly without the drawing |
| `src/intel3d.rs` | A scene as Ivy Bridge's commands and states (`scene`), an app's parts checked (`parts`), the depth buffer's tiled layout, the X driver's programs |
| `src/intel3dplay.rs` | Those commands carried out by the processor: the pretend chip |
| `src/intelrender.rs` | `Stage3d` (a stage's memory on the chip and its jobs), the start-up test `test_scene` |
| `src/user.rs`, `src/appabi.rs` | `call::RENDER3D`'s `SCENES`, `PICTURE`, `FORGET`, `SCENE`: every corner number and picture an app names is checked in the engines' memory, where the app can't change it afterwards, before the chip sees it |

**Checked without the chip.** `intel3dplay` carries out a render job's commands as the
chip's manuals say, and refuses what it doesn't know: an unknown command, a wrong length, a
state pointing outside the job's memory, a program that isn't made of the X driver's pieces.
Given the two tests that passed on the real E6530 (rectangles and triangles, unchanged), it
gives the same answers the chip gave, to the last step of 255, which is the reason to
believe its reading of the commands. (One rule of the chip's that the player keeps and Theos's commands must: a binding table is
told to the chip in 16 bits, so it has to lie in the first 64 KiB of the states' memory;
the tables are kept at its start.) `tools/g3dtest chip` then draws ten scenes both ways
(the processor's, and through the stage's calls to the pretend chip) and compares: the
pictures differ by 0.2 of 255 on average, 0.1% of pixels by more than 24 (edges). With the
boot option `fakeengines` QEMU does the same from an app to its window: Mines, Solitaire,
Sudoku, Neon Grill and Experiments were opened so in the ARM build under KVM. (The PC
build under QEMU's emulation runs the driver's three start-up tests through the player
with the same answers, but an app's whole scene takes the player over 20 seconds there,
and the guard stops an app that long without an answer.) What this can't
check is the chip itself: whether Ivy Bridge takes these states as written (the stencil
buffer, the opacity test, several draws in one job are new), and how long the copies take.
So the start-up test on the real chip is the judge, and it's made to lose as little as it
can: what's proven is tried first, a picture's holes and the shadows' marks last and each
granted apart (the stage leaves a thing with holes, or a table's shadows, to the processor
where the chip lacks one), and a job that stops the engine costs only what that job tried.

**Tried on the E6530 on 19 December (build 9994a7a)**: `intelrender: scenes work` (two draws
in a job in 33 us; holes in pictures and shadows on a table too), and the Experiments' scenes
went to the chip (the first: 1724 x 917, 5 draws, 3,390 triangles, the chip 17.4 ms; shadows
from the lamp drawn by it too). Its first twenty jobs took on average 0.03 ms checking and
copying corners, 2.0 ms copying the picture and depths to the chip, 17.2 ms for the chip's
drawing and 10.2 ms copying back, so the stage's quality steps dropped to plain pictures,
and at times back to the processor. The chip's own drawing is most of it, and Theos had
never asked the chip for a clock: on these chips the graphics runs at whatever the firmware
left until a driver asks (i915 does). So now it asks (`intelgt::clock_busy`): the clock's
range is read at start (`RP_STATE_CAP`, through the memory controller's registers mirrored
in the chip's, steps of 50 MHz), and while 3D jobs come the fastest is asked for
(`RPNSWREQ`, as i915 asks on Sandy and Ivy Bridge); two seconds after the last job, the clock
the firmware left is asked for again (never lower, so the blitter that puts the desktop on
the screen is no slower than before). *Waiting for the next log*: `intelgt: the graphics
clock runs at N MHz (it goes from N to N MHz, N for long)` and `intelgt: 3D jobs: the fastest
graphics clock asked for: N MHz before, N MHz now`, then the jobs' times again.

**What the next log from the E6530 must show** (build after 2026-12-15, `intelgt::REV` 4, so
the engines get a fresh trial):

- `intelrender: scenes work (two draws in a job, a picture times a coloured light,
  highlights, glass; depths read back and put back; a 64x48 job of two draws in N us);
  holes in pictures too; shadows on a table too`. The test goes a step at a time, so what's
  off is named: `scenes aren't drawn by the chip: <which step> was 0x.. (worked out: about
  0x..)`, `the depths read back aren't where they were drawn`, `glass was remembered in the
  depths`, or `a scene's job didn't finish` with the render engine's registers before it.
  The two newest states are tried last and granted apart: `a hole in a picture wasn't left
  out (...)` or `a shadow in two pieces didn't darken each pixel once (...)` leave the rest
  in use, with `things whose pictures have holes are the processor's` or `shadows on a
  table are the processor's`. If a job stopped the engine it's started again (`a scene's
  job stopped the render engine: started again, for what worked before`), so nothing that
  worked before is lost.
- With Mines, Solitaire, Sudoku, Neon Grill or Experiments open: `<app>: its 3D scenes are
  drawn by the graphics chip (the first: WxH, N draws of C corners and T triangles, P
  pictures; the chip took N us)`.
- After an app's first twenty jobs, and again after three hundred, where the time goes:
  `<app>: its first 20 jobs for the graphics chip (WxH) took on average N us checking and
  copying corners, N us copying the picture and depths to the chip, N us for the chip's
  drawing, N us copying back`. This is what the next step is chosen by: if the copies are
  most of it, the picture stays in the chip's memory next; if the chip's drawing is, the
  states want looking at. (In QEMU on a Raspberry Pi, the debug kernel and the pretend
  chip: 0.5 ms, 2.8 ms, 267 ms and 2.4 ms for the pinball table at 692x655, which says
  only that the line works.)
- The stage's line after forty pictures: `3d: games: pictures with ... by the graphics chip
  (N ms in its calls, copied back Kx) (WxH; the last picture N ms: ...)`: the time to
  compare with the processor's 30 to 160 ms. Or `the graphics chip's pictures took long:
  now ...` if the copies cost more than the chip saves.

**Not done:** four samples a pixel on the chip (it can; or the picture drawn at twice the
size and halved by `rects`), the far ground's smaller copies (the chip's samplers take
them, laid out its own way), the stage's picture and depths kept in the engines' memory
instead of copied (the kept part of a pinball table is sent to the chip every picture
now), chrome as a looked-up picture, the lamp's shadow map drawn by the chip, and Theos's
own shaders as the chip's programs (an assembler for its execution units; `intel3dplay`
would then check each program). The desktop's windows as layers is a separate piece (above).
Sandy Bridge, Haswell and later chips need their own states.

**The overlay plane** (`intel::overlay_*`, used by Videos). Each pipe can lay one more
picture into its main one: the sprite plane. It takes video as decoders make it (YUV 4:2:2,
two bytes a pixel), converts it to RGB and enlarges it as the picture goes to the screen.
Each decoded frame Videos hands Theos (Videos runs separately: `call::VIDEO_FRAME`) is
copied into the plane's hidden frame (two frames, shown in turn: never half copied) and the
display engine does the rest, where before the processor
converted and scaled every pixel and then sent the result. Where the video shows is decided
pixel by pixel by a key colour (a dark purple nothing else uses): the player paints its
picture's rectangle in it once, and its controls, menus and other windows cover the video
like anything else. Programmed as i915's ivb_sprite code does (stride, position, size, the
scaler, the key, the control word, then the surface address, which arms it for the next
refresh); the low-power watermarks are off while it's on and the pipe's sprite level is set.
It's trusted only if the plane says within 50 ms that it shows the frame. Used when the
desktop is shown as it is on the one screen and nothing reads the desktop's picture (the
Recording Studio, the magnifier; a screenshot has the video drawn into the picture for that
moment); for videos up to 2048 wide, not shrunk below half. Otherwise, and on every other
chip, videos are drawn as before.

## Laptops with two graphics chips (src/nvidia/optimus.rs)

Many laptops pair Intel's graphics with an NVIDIA chip ("Optimus"). The laptop's own screen
is always the Intel chip's. The sockets are another matter: on a good number of business
laptops (Dell's Latitude E6x30 and Precision, ThinkPad T and W models) HDMI, DisplayPort and
the docking station's digital sockets are wired to the NVIDIA chip only, and VGA to Intel's.
A second monitor on such a socket needs a driver for the NVIDIA chip's display engine, and
for chips from before 2018 that engine isn't the "nvdisplay" one the RTX driver above speaks
but its predecessor (nouveau's nv50 to gf119 display code), with the chip not even started:
the firmware never runs its VBIOS.

**Stage 1 (2026-12-03), which only looks:**
1. If the chip is there but its registers read all ones: log its PCI command register, power
   state and the bridge above it; switch on the register window's decoding and power state
   D0 (keeping its address registers across that), and read again.
2. What it is; whether the firmware started it (0x2240c bit 1, nouveau's
   gf100_devinit_preinit); whether it has a display engine at all (0x22500 bit 0: some
   chips are for drawing only and have no sockets).
3. Its VBIOS: from the card's own ROM chip if it has one, else from the laptop's firmware
   through the ACPI method `_ROM` (4096 bytes a call, run with the same interpreter as the
   battery's code, on a worker core). Then the VBIOS's table of sockets, as for the RTX cards.
4. Each socket's hot-plug pin (nouveau gpio/nv50.c: four bits a line; from the last Fermi
   chips on, gf119.c: a register a line) and its monitor's EDID over the socket's I2C lines,
   driven a bit at a time (i2c/bit.c over busnv50.c or busgf119.c).
The log then says which sockets are this chip's ("these sockets are wired to this chip, which
Theos can't light yet: HDMI 1, ..."), and F12 then S saves the VBIOS, a register snapshot and
the EDIDs. Checked in QEMU with a table whose `_ROM` is written as the Latitude E6530's
firmware writes it (boot option `testoptimus`): the image arrives whole and its sockets are
listed. Nothing on a real chip has run yet.

**Stage 2 (2026-12-03): starting the chip.** A chip the firmware never started has to be
brought up by its VBIOS's start-up scripts, a small bytecode nouveau calls "devinit"
(bios/init.c). `bios.rs` had the opcodes the RTX cards' DisplayPort scripts use; it now has
all of nouveau's (about seventy: register writes picked by straps or by the board's memory
configuration, repeats, the VGA registers at 0x601000, the GPIO lines' starting states, the
display clocks' wake-up). As in nouveau on these chips, clocks other than the pixel clocks
aren't set from scripts, and scripts' I2C devices aren't driven (both counted in the log).
For Fermi chips with the older pins (GF100 to GF108) `optimus::start` then does what
nouveau's nvbios_post and nv50_devinit_init do: every script in the table, the pins to
their defaults, each output's own first script. Two guards: every script is first followed
to its end without running anything, so an opcode or length Theos has wrong stops it before
a single write; and it's tried once. It runs when one of the chip's sockets says a monitor
is plugged in, or when the diagnostics are saved (F12, then S); afterwards the sockets and
EDIDs are read again and the log says whether the chip now reports itself started (0x2240c
bit 1) and how much memory it has. Checked on the Pi against made-up scripts only (no Fermi
VBIOS is at hand until the laptop's is saved); the 3080's VBIOS has no such scripts.

What a second chip tells is saved by itself, once, half a minute after start (`LASTLOG.TXT`
with the VBIOS and registers), so it reaches the stick without anyone pressing a key.

**Lighting HDMI (`src/nvidia/evo.rs`), as far as the laptop has got:** with a monitor
answering on a TMDS socket the chip is started, a test picture goes into its video memory,
and the older display engine's core channel is started and given nouveau's mode-set
commands (`tools/nvtest light` runs all of it against a pretend chip and engine: 15 checks).
On the Latitude E6530 (GF108, an LG ULTRAGEAR on HDMI) the engine first read its commands
from the wrong page (fixed: the command buffer is in video memory, where nouveau keeps it;
on 6 December the engine read all 192 bytes). It then refused the final UPDATE as
"invalid state", code 0x0e. Making the picture's context DMA as nouveau makes the display's
(7 December) changed nothing: the same refusal, word for word. The register snapshot shows
the engine kept some of the head's values (the colour format, the context DMA, the cursor,
the colour settings) but not the pixel clock, the raster, the picture's size and place or
the viewport, which still read as they were at power-on.

Both nouveaus do things first that Theos didn't: they give the core channel a notifier and
ask the engine what it can do (GET_CAPABILITIES), start both heads' cursor channels, allow
each head's base channel and start it. So the mode set is now tried with one more of these
each time it's refused, in turn, all in one boot (capabilities; cursor channels; the base
channel allowed; the base channel started; the older nouveau's own value for that, 0x311
on both heads), and the log says each refusal's code and what the engine wrote into the
notifier. The snapshot now also covers the rest of the display's channel and head state.

**13 and 15 December: the engine takes everything and keeps no timing.** Sent in parts
(an update with nothing new, then the output alone, then the head's timing, then the
picture), nothing was refused any more, the socket's two VBIOS scripts ran, and still the
monitor stayed dark. The log of what the engine held after each update says why: it
kept the picture's place, size, format and viewport, and the output, but none of the
head's timing: not the pixel clock, not the raster, not the cursor's control. And the
output alone, attached to a head with no timing, had made that head count as in use (at
the engine's own start-up raster, 8 by 5), which is why the full mode set after it went
through without lighting anything. So the question is no longer "which update does it
refuse" but "what does a head want before it keeps a timing".

What was looked at for that, and what came of it:

- *The chip's start-up scripts.* They ask for no clock (Theos now sets a pixel clock a
  script asks for, as nouveau's `gf100_devinit_pll_set` does, but the E6530's ask for
  none). What Theos leaves out of them is four things on the board's own I2C lines
  (a chip at addresses 0x30 and 0x31 given some values; a question to one at 0x54 that
  can't come out true), now said in the log; none is the display's.
- *The VGA registers' lock.* nouveau unlocks them before the scripts; Theos does now too,
  though the E6530's scripts unlock them themselves, 43 writes in.
- **Each output's power for normal use.** The last thing nouveau does at start-up
  (`nvkm_disp_init`) is to set every output it has to "fully on when attached to a head"
  (`nv50_sor_power`, `nv50_dac_power`). Theos never did, and the laptop's logs show it:
  "SOR 3 power 0x0". It does now (`evo::powers`). Whether this is what the head was
  waiting for can't be told from here.

So the next start settles it either way. Before anything is attached to a head, each
head is sent a pixel clock, a raster, a cursor control and a viewport size, with no
update, and read back (`evo::keeps`). If it keeps no timing, one more thing is done and
it's asked again, in turn: the cursor channels started; the display taken from the
chip's VGA side whether it asked to hand it over or not (nouveau does that only when
asked); the head's pixel clock PLL set beforehand; both base channels started; the raster
handed over through the engine's register for single commands. The first that makes a
head keep its timing is said in the log, the mode is then set once, whole, on that head
(head 1 if only it will), and what the unused head was sent is put back first.
`tools/nvtest light` has a pretend head for each of these (it keeps no timing until
that one thing is done) and one that never does: 36 checks. *Waiting for the next log*:
the lines to read are `nvidia:   the outputs' power for normal use: ...`, then
`nvidia:   head 0 as it is after start-up: it keeps ...` and those after it.

**17 December: the heads keep their timing; the update is refused.** The log of 17
December has both heads keeping their timing straight after start-up (powering the outputs
for normal use did it). The whole mode set was then refused on every one of the five ways,
"invalid state" (code 0x0e) on the final UPDATE, with every command read. Held word by
word against nouveau's headers, all Theos sends matches; what it didn't do is the one thing
nouveau always does on these chips: give the base channel the picture too and update the
two together, each waiting for the other. That's now a sixth way (`Step::BasePicture`;
`tools/nvtest light`, 36 checks). *Waiting for the next log*: `nvidia:   head 0's base
channel given the picture (60 bytes, read; ...)` and whether `HDMI 1: lit` follows. If it's
refused still, a register dump from Linux's nouveau on the laptop, once it has lit the
monitor, is the way to compare.

**19 December: refused on the sixth way too.** With an ASUS VG249 on HDMI (1920 x 1080 at
60 Hz, its EDID read), the chip started, both heads kept their timing, and the base channel
was given the picture, but the final update was refused as before, "invalid state" (code
0x0e), on all six ways. One new thing: the base channel hadn't read all its commands when
the core's update came ("60 bytes, not all read yet"). Every way nouveau has of doing it has
now been tried as nouveau does it, so the next step is to see the engine as nouveau leaves it
with the monitor lit: `tools/nvdump.py`, run with `sudo` from a Linux live stick on the
laptop with the monitor showing the desktop, reads the same registers Theos saves in
NVREGS.BIN (the same list, the same form) and writes NVREGS-LINUX.BIN beside itself. The two
files, held register by register, say what nouveau's engine holds that Theos's doesn't.

**28 December: lit, and the chip's two orders of memory.** The monitor lit once the
raster's four values (its size, where its sync ends, where its blanking ends and starts)
went to a head in one command the first time the head heard of a raster; sent the size
alone first, the head kept the size and dropped the other three, and every update was
refused as "invalid state". No dump from Linux was needed.

What the monitor then showed was everything five times side by side, rows mixed. A film of
it, held against the log, showed why: **the display engine reads the picture's memory in
another order than the BAR0 window (PRAMIN) does.** BAR1 mapped by the chip's big pages (64
KiB here; register 0x100c80's lowest bit says 64 or 128) goes by the engine's order; BAR1
mapped by 4 KiB pages goes by the window's, to the pixel. Inside each 64 KiB the kibibytes
change places: the one numbered n (0 to 62) the engine's way is the one numbered 4n mod 63
the window's way, so one in sixteen is in the same place both ways. Why the chip has two
orders isn't known here; nouveau always maps a picture by big pages, and would never meet
the other.

So on these chips (`evo.rs`): a picture is only ever written through BAR1 mapped by big
pages (the page directory's entry names a table of big pages in its low half, as nouveau's
`gf100_vmm_pgd_pde` does), the test picture included; the BAR0 window is for the engine's
own objects, the page tables, and for filling the picture's memory with one colour. And
nothing read back through the window says what a monitor shows. Lit that way on the
laptop the same night.

**A monitor plugged in later: the chip's hot-plug interrupt (`optimus.rs`).** A chip left
unstarted because nothing was plugged in as Theos started isn't looked at again and again:
it's made to interrupt when a socket's hot-plug pin changes (nouveau's `gpio/g94.c`,
`mc/gt215.c`, `pci/nv40.c`; envytools on PMC's interrupts). The pins' changes are switched
on in 0xe050 and 0xe070 (going high in each one's low half, going low in its high half)
and show in 0xe054 and 0xe074; the pins are bit 21 of 0x100, let through by 0x640; 0x140
switches hardware (bit 0) and software (bit 1) interrupts on; bit 31 of 0x100 is the
software interrupt, which Theos raises once to prove the interrupt arrives before relying
on it; after each MSI, 0xff to byte 0x68 of the chip's PCI configuration lets it send the
next. A second after a pin changes the pins are read, and a monitor that's there has the
chip started and is lit as at start-up, with those registers put back first. Unproven,
the pins are read every two seconds. *Untried on a laptop.*

## Tested PCs

- **GeForce RTX 3080 Founders Edition 10 GB (GA102, Ampere, 2020)**, 1920x1080: recognised
  correctly, works through the firmware's screen. Stage 1 read it correctly: 10 GiB, 4 heads,
  4 outputs, 8 windows; head 0 1920x1080 at 60 Hz on output 2 (DisplayPort); connectors
  DisplayPort 1-3 and HDMI, with monitors detected on DisplayPort 2 (the one shown) and
  DisplayPort 3. Stage 2 read both monitors over AUX: an ASUS VG249 on DisplayPort 2
  (DisplayPort 1.1, 4 lanes at 2.7 Gbit/s, 1920x1080 at 60 Hz; its EDID matched the
  firmware's copy byte for byte) and an LG ULTRAGEAR on DisplayPort 3 (DisplayPort 1.2,
  4 lanes at 5.4 Gbit/s, 2560x1440 at 144 Hz). The firmware's display channels are found shut
  down, with head 0 and window 0 still showing its picture from their armed state. The NVIDIA
  driver is being built on it. Games (3D) need NVIDIA's GSP firmware and a full 3D driver:
  part of the long-term goal below, not started.
  A second monitor works without a driver when the PC's firmware switches it on: the log
  says how many screens it set up (`display: the firmware set up N screen(s)`), and the
  desktop spreads onto the second (since 2026-12-13; Theos's boot loader stopped on such a PC
  before then, with a black screen).

## What's needed from you

Run Theos on each PC and look at Settings > About (or the `gpu:` lines in the diagnostics
log, F12). The names there tell which family to start with. Then each new driver step is
tried on that PC before it's switched on for everyone.
