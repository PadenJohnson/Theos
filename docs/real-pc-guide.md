# Running Theos on a real PC

This guide covers making a Theos USB stick, booting a PC from it, and what to report back.
Theos runs entirely from the stick. It doesn't change the PC's internal disk unless you
explicitly choose **Set up Theos storage** (in Files, under **Drives**).

## 1. Get the files

The quickest way: download them from the
[latest release](https://github.com/PadenJohnson/Theos/releases/tag/latest)
(`theos.img.xz`, about 1.1 GB with the Family Pack, for a stick of 4 GB or more;
`theos-small.img.xz`, the same without the Family Pack, for a stick of 1 GB or more; Rufus and
Etcher write either as it is, no unpacking needed; or `theos-usb.zip` for option B below). It's
rebuilt and boot-tested every time new work is pushed.

**Encyclopedias** (Wikipedia and others from library.kiwix.org) were never in the images: put
the `.zim` file on a USB drive, plug it in, and Discover reads it from there. Its list
offers **Keep on this computer** (copied into Theos storage in the background) and, for a newer
edition of one already kept (same name, a later date at the end), **Update** (the old edition
goes once the new one is whole).

Or build them yourself in the project folder, on Windows:

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\make-usb.ps1
```

or on Linux (including a Raspberry Pi; needs a C compiler besides Rust):

```bash
tools/make-usb.sh
```

This creates:

| Output | Use it for |
|---|---|
| `dist\theos.img` (195 MB) | **Recommended.** Written to a stick with Rufus or balenaEtcher. Boots on UEFI *and* old BIOS PCs, and keeps your photo library on the stick. |
| `dist\theos-usb\` | Files to copy onto a FAT32 stick. UEFI PCs only, no library on the stick. |

## 2. Make the stick

Use a stick you don't need: **writing the image erases it.** Any size works; 8 GB or more
leaves plenty of room for photos.

**Option A, disk image (recommended)**

1. Download [Rufus](https://rufus.ie) (Windows) or [balenaEtcher](https://etcher.balena.io).
2. Rufus: pick the stick under *Device*, click *SELECT* and choose `dist\theos.img`, click
   *START*. If it asks, choose **DD Image mode**. Etcher: *Flash from file* → `theos.img`
   (or the downloaded `theos.img.xz`) → select the stick → *Flash*.
3. Windows may say the stick needs formatting afterwards. **Click Cancel.** That's normal,
   because Windows can't read Theos's library partition.

**Option B, copy files**

1. Format the stick as **FAT32** (File Explorer → right-click the stick → *Format*). Windows
   only offers FAT32 for sticks up to 32 GB.
2. Copy the *contents* of `dist\theos-usb\` (the `EFI` and `boot` folders) to the stick, or
   let the script do it: `.\tools\make-usb.ps1 -CopyTo E:` (use your stick's letter; it
   refuses anything that isn't a removable FAT32 drive, and never formats).

## 3. Boot the PC from the stick

1. **Secure Boot can stay on.** (If the PC refuses the stick outright, look in the firmware
   setup for *Allow Microsoft 3rd Party UEFI CA* and turn it on; some Lenovo and Surface
   PCs have it off.)
2. Plug in the stick, power on, and press the **boot menu key** right away:

   | Brand | Boot menu key |
   |---|---|
   | Dell | F12 |
   | HP | F9 (or Esc, then F9) |
   | Lenovo | F12 (laptops: Fn+F12, or the small Novo button) |
   | ASUS | F8 (laptops: Esc) |
   | Acer | F12 (enable "F12 Boot Menu" in setup first) |
   | MSI | F11 |
   | Gigabyte | F12 |
   | ASRock | F11 |

3. Pick the entry that starts with **UEFI:** followed by your stick's name.

Theos's desktop should appear within a few seconds.

### The first time with Secure Boot on (once per PC)

Theos starts through *shim*, the Microsoft-signed starter Linux uses. The first time, shim
doesn't know Theos yet and asks you to approve it:

1. A blue box says **Verification failed: (0x1A) Security Violation**. Press **Enter**.
2. "Shim UEFI key management" counts down from ten: press any key before it ends. (If it
   ends, the PC goes on to whatever it starts next: start from the stick again and the box
   comes back.)
3. Choose **Enroll key from disk** (with the arrow keys and Enter).
4. Choose the stick (**THEOSBOOT**), then **THEOS-SECURE-BOOT.cer**.
5. Choose **Continue**, then **Yes**, then **Reboot**.

After that, Theos starts with no questions, from the stick or after installing it, and so
does every later Theos: what the PC accepted is the key Theos's boot loaders are signed
with, and the boot loader in its turn checks that Theos itself is signed by its makers.
With Secure Boot off, none of this appears.

**A stick with no THEOS-SECURE-BOOT.cer** (one made before 28 December 2026, or made on a
computer without the signing tool): in step 3 choose **Enroll hash from disk**, and in step
4 **THEOS-SECURE-BOOT.efi** (on a stick made before Theos was renamed in December 2026:
**SOLONBOOT** and **SOLON-SECURE-BOOT.efi**). That accepts the one boot loader the stick
carries; a PC asks again, the same way, when a stick comes with a newer boot loader. The
first stick that has the `.cer` file is the last time it asks.

## 4. What to expect

- **First boot from the image (Option A):** Theos automatically sets up a "Theos Library"
  partition in the rest of the stick. Photos you import, and edited photos, are kept there
  and travel with the stick. Photos' **Bring in photos** shows it under *This computer →
  Theos storage*.
  Then, in the background, Theos puts the **Family Pack** that comes with it into that
  storage (about 1 GB: a note says when it starts and when it's done, a few minutes on a
  USB 3 stick): photos in Photos, cartoons and films in Videos, songs in Music and picture
  books in Books, to keep or delete like your own. Use a stick of 4 GB or more.
- **Option B sticks** have no library; you can view photos from other drives but not
  import or save edits, unless the PC has free internal disk space for *Set up Theos storage*.
- **Other USB drives and SD card readers are only written to when you ask.** Files can add
  copies to them (it never changes or deletes what is already there), and Drives can erase one
  after two warnings. Theos never erases an internal disk or its own stick.
- **Internal disks** (NVMe/SATA) are detected but not touched unless you confirm *Set up
  Theos storage*, which only ever uses empty space.
- To go back to Windows: shut down, remove the stick, and turn the PC on.
- **The Calculator is as it was when it's opened again** (new, 23 December 2026; seen on
  a real laptop the same day), and so is any app written in Bravo. To try it: work a
  sum half out, wait three seconds, hold the power button until the PC is off, start
  Theos again and open the Calculator: the sum should be there. The log (F12) then has
  the line `bravo: Calculator: what it remembered was read`.
- **The Clock's timer and stopwatch go on without it** (new, 23 December 2026; not tried
  on a real computer yet). To try it: start a 3-minute timer and the stopwatch, turn
  Theos off (or cut the power), start it again and open the Clock. The stopwatch should
  have gone on, and the timer rings when its three minutes are up.
- **How fast a shader written in Bravo is on this PC** (new, 23 December 2026; tried on
  one real PC so far, a Core i7 laptop of 2012: right, and 1 to 1.5 times the Rust
  shader's time). Open
  the **Terminal** (Applications, More), type `test shaders` and press Enter (`tests`
  lists every test the Terminal carries, in groups; `test all` runs them all). After a
  few seconds it says `ok    shaders: ...`, with how long a cube and a ball took to draw
  by the shader written in Rust, by the Bravo one's instructions worked out, and by the
  processor's own code made from them. The same line goes into the log (F12, then S
  saves it on the stick). `FAIL` there, or the Terminal closing, is worth a photo.

## 5. Known limits on real hardware

- **Laptop touchpads** on I2C (most laptops since about 2016) are new and not yet tried on a
  real laptop; if yours doesn't move the pointer, plug in a USB mouse. Laptop keyboards
  usually work. Older laptops' ALPS and Synaptics PS/2 touchpads scroll with two fingers (new);
  any other works as a mouse.
- **A second monitor on Intel graphics** is lit on Sandy and Ivy Bridge laptops (HDMI, VGA, a
  dock's DVI); VGA works on a Latitude E6530. If it stays dark, F12 then S saves the log
  (lines starting `intel:`) to the stick. On laptops that also have an NVIDIA chip, the HDMI
  and DisplayPort sockets may be wired to that chip (the log's `nvidia:` lines say which
  sockets are its). An HDMI monitor there was lit on a Latitude E6530 on 28 December 2026,
  with a picture that isn't right yet; DisplayPort isn't lit: VGA is the sure one for now.
  To help with that, on a
  laptop whose HDMI monitor Linux lights: start a Linux live stick (Ubuntu or Fedora) with
  the monitor plugged in and showing the desktop, put `tools/nvdump.py` on the Theos stick,
  and run `sudo python3 nvdump.py` from there. It only reads the NVIDIA chip's display
  registers, and writes NVREGS-LINUX.BIN beside itself for comparing with Theos's own.
- **A second monitor on an NVIDIA card** is lit on RTX 30 series cards over DisplayPort
  (works on an RTX 3080); HDMI and DVI sockets, and RTX 20 and GTX 16 series cards, are new
  and not yet tried. If it stays dark, press F12, then L to try again, then S to save the log
  (lines starting `nvidia:`) to the stick. RTX 40 series cards can't be lit by Theos.
- **Very high-resolution screens** (4K): choose Large or Extra large text in Settings.
- **Built-in SD card slots** work when they're the standard kind (most laptops); Realtek's
  own card readers (many laptops since about 2014) don't yet: use a USB card reader there.
- **No Wi-Fi or networking**: that's by design.
- **Sound** works with Intel High Definition Audio, the sound chip in nearly every PC since
  about 2005. Sound over HDMI to a TV isn't supported yet. If the Video Editor says
  "(no sound card)", F12 shows what Theos found (lines starting with `hda:`).
- **Videos**: phone videos in H.264 (most Android phones, and iPhones set to "Most
  Compatible") and camera .avi videos play in Videos and work in the Video Editor. iPhone
  videos in HEVC ("High Efficiency", the iPhone default) can't be played yet. Big 1080p and 4K
  videos may play jerkily on slower PCs: Theos decodes them on one processor core.
- Exported movies (in the Videos folder) are MP4 with H.264 picture and FLAC sound. They
  play in Windows' own player (checked). Most recent phones and web browsers handle FLAC
  sound in MP4 too, but some players and TVs may show the picture without sound.

## 6. Reporting how it went

- **F12** shows Theos's diagnostics: the boot log, including which USB devices, disks and
  screen size were found. Take a photo of it, or press S there to save it on the stick as
  `THEOSLOG.TXT`. Turning Theos off or restarting it from its menu also leaves the session's
  log on the stick, as `LASTLOG.TXT`; and Theos keeps that file up to date by itself as
  it's used (every two minutes when the keys and the pointer are still, and after an app is
  closed; not while sound is playing), so a computer that's switched off by its button, or
  that hangs, still leaves a log.
- **If something looks wrong, mark the moment**: F12, then M. A line goes into the log
  (`MARK 1`, `MARK 2`, ...) with the time, and a picture of the screen as it was (without
  the diagnostics over it) is saved beside the log as `MARK01.PNG`, `MARK02.PNG`, ... So
  what happened just before, and what it looked like, can be found afterwards. Nothing
  else needs writing down, though a word about what it was helps. (Print Screen still
  saves a picture to Photos > Screenshots at any time; Alt with it, only the window in
  front.)
- **What the log holds**: each line has the time in front; a click is logged with what it
  landed on (which app's window and where in it, the taskbar, the menu); Music and Videos
  say what they found, what couldn't be played and why, and how each song and film went
  (pauses, jumps, gaps in the sound, pictures that came late). Keys that are typed aren't
  logged. `tools/testlog.py LASTLOG.TXT` on another computer gives the short account.
- **If an app stops** (a notice says "... stopped working and was closed"), Theos saves the
  log by itself at that moment, as `STOPPED.TXT`: nothing to press, and it's there however
  the computer is turned off afterwards. The notice says when it was saved. A Theos started
  from the computer's own disk saves it there, and on a Theos stick too if one is plugged
  in; if none was, the next start from the stick brings it over as `DISK-STOPPED.TXT` (with
  that Theos's other logs, `DISK-LASTLOG.TXT` and `DISK-THEOSLOG.TXT`), once the log is
  saved in any of the ways above. So for something that went wrong while Theos ran from
  the disk: plug the stick in before it happens, or start once from the stick afterwards
  and turn Theos off from its menu.
- If Theos itself hits a problem it shows a **red "Theos stopped" screen** with details.
  Nothing can be saved then: take a photo of it.
- If nothing appears after choosing the stick, note the last thing on screen (a black
  screen, a "Theos couldn't start" message, or the PC returning to its boot menu) and the PC's
  make and model.
- If the laptop doesn't wake from **deep sleep** and has to be switched off with the power
  button, note which keyboard lights (Caps Lock, Num Lock, Scroll Lock) were on, and whether
  the power light was pulsing (asleep) or steady: Theos lights them as it goes (Scroll Lock
  alone: it got stuck getting ready, before sleeping; none: it slept, but the processor
  never came back to Theos; Caps: Theos's code runs again; Caps + Num: the firmware's wake-up
  method finished; all three: the devices are set up again, only the screen is left). Theos saved its log as `SLEEPLOG.TXT` on the stick just
  before sleeping, and the next time it starts it switches to light sleep by itself.

To check the crash screen itself, add the line `    cmdline: crashtest` to the end of
`boot\theos.conf` on the stick (`boot\limine.conf` on a stick made before December 2026):
Theos will show the red screen two seconds after starting.
Remove the line afterwards.

## On a Steam Deck

New on 23 December 2026 and **not yet tried on one**; both models (the first, with an LCD,
and the OLED one) are meant.

1. With the Deck off and the stick in its USB-C socket (through a hub or a dock if the
   stick's plug is the older kind), hold **Volume Down** and press **Power**: the
   firmware's list of what to start from appears. Choose the stick.
2. The desktop should come up the right way round, 1280 by 800. The Deck's screen is a
   tall panel lying on its side, and Theos turns its picture for it on a computer that
   says it's a Deck.
3. The right pad should move the pointer and the right trigger click, if Theos takes the
   Deck's built-in mouse (it isn't the simple kind; a USB mouse works if not). Touching
   the screen should work as on a laptop's touch screen, and after the first touch a
   keyboard button appears in the taskbar.
4. To send word of how it went: turn Theos off from its own menu (the round button at the
   taskbar's right end). That saves the log on the stick as `LASTLOG.TXT`, with no
   keyboard needed.

What isn't there yet: sound from the Deck's own speakers, the brightness and volume
buttons, the microSD slot, and its graphics chip (the processor draws). Deep sleep is
tried once; if the screen stays dark after it, hold Power until the Deck turns off, and
Theos keeps to light sleep from then on.

If the picture is on its side or upside down, add `    cmdline: turn=left` (or `turn=over`,
or `turn=none`) to the end of `boot\theos.conf` on the stick. If it's slanted or in
stripes, the log's first line that starts `display: the firmware's picture is` says what
Theos has to be told.

## Phones

Plug the phone into the PC with its charging cable (a cable that only charges won't work).

- **Android:** unlock the phone, pull down the notification "Charging this device via USB",
  tap it and choose **File transfer** (sometimes called MTP). The phone then appears in Files
  and in Photos' **Bring in photos**. If Theos shows "Unlock the phone..." first, do that and
  click the phone's row there.
- **iPhone:** unlock it and tap **Trust** (or **Allow**) when it asks about this computer.
  Theos sees the photos and videos in the camera roll (Apple doesn't let other computers see
  other files). If the iPhone is set to save photos as HEIC, keep *Settings > Photos >
  Transfer to Mac or PC* on **Automatic** so it sends ordinary JPEG photos.
- **Cameras:** turn the camera on; some need a "PC connection" or "MTP/PTP" USB setting.

In Photos, click **Bring in photos**, open the phone and press **Import new photos &
videos**: everything that wasn't imported before is copied into Theos storage (a folder named
with today's date and the phone). Pressing it again later only copies the new ones. Theos
never changes or deletes anything on the phone.

## Installing on the computer's disk

Once Theos works well from the stick, it can live on the computer's own disk instead:

1. Start the PC from the Theos stick.
2. Open **Files**, click **Drives** at the bottom left, and press **Install Theos here** on the
   internal disk. (Theos also offers this once at startup.)
3. Read the two warnings: **everything on that disk is erased** (Windows, programs, files).
   Copy anything you want to keep onto a USB drive first.
4. Theos copies itself and everything in its storage on the stick (photos, documents,
   settings) to the disk.
5. Press **Restart now** and start **once more from the stick** (the boot menu: F12 on a
   Dell). Theos's loader sees Theos on the disk and adds it to the PC's list of what to start,
   as "Theos", first ("Theos: this computer will now start Theos from its own disk" shows for
   a moment). Many PCs, Dells among them, don't look on their own disk otherwise: a black
   screen, or the old Windows entry that no longer works.
6. Take the stick out. From then on the PC starts Theos from its disk.
7. Files over 256 MB on the stick (the encyclopedias) aren't copied while installing, so it
   takes a minute or two: plug the stick in once Theos runs from the disk, and they're copied
   in the background while you use it (a notice says when it starts and when it's done).

If it still starts the old system, pick **Theos** in the boot menu at power-on (often F12, F9,
F8 or Esc), or put it first in the firmware's boot order. Disks with 4K sectors aren't
supported by the installer yet.

**Reporting from an installed Theos:** F12 then S saves the log on the computer's disk and,
when a USB drive is plugged in, on that drive too (a Theos stick's boot partition first), so
the stick can still carry it to another computer. Starting from the stick, F12 then S also
copies the installed Theos's last logs (DISK-LASTLOG.TXT, DISK-THEOSLOG.TXT).

## Updating an installed Theos

No reinstall needed: download the [latest release](https://github.com/PadenJohnson/Theos/releases/tag/latest)
or build the new version, then either write `dist\theos.img` to a
USB stick, or copy the `dist\theos-usb` folder's contents (the `boot` folder is what matters)
onto any FAT32 or exFAT USB drive. On the installed PC, plug it in, open **Files**, click
**Drives** and press **Update from USB** on the internal disk. Theos shows both versions (with their dates) and
whether the USB one is newer, then replaces only the system; photos, documents and settings
stay. Restart to use the new version. (A new version that changes the bootloader itself
would need a reinstall; normal updates don't.)

**If a new version doesn't start** (new on 23 December 2026, on a stick or disk whose boot
loader is from that date on): turn the computer off and on again. Theos starts the version
before by itself and says so; the new one gets one more try at the start after that, and
if it fails again the version before stays. To choose by hand, hold the **Down arrow** or
**Space** as Theos starts (on a Steam Deck: Down on the D-pad): two lines appear, the
newest version and the one before. Settings > About says which is running.

## If the screen stays black

(On a stick whose boot loader is from the last night of 23 December 2026 on.) Theos's loader
says what it's doing, so a photo of the screen says where it stopped:

- **"Starting Theos: ..."**: the computer's own start-up software stopped in that step.
  Give "reading it, 12 of 43 MB" a minute or two on an old computer: it may only be slow.
- **Squares in the lower left corner**: it got further. How many there are says how far,
  so make sure they're in the photo.
- **Nothing at all**: Theos's loader wasn't started, or the screen isn't the one it uses.

Then turn the computer off, and in the boot menu choose the stick's **other** entry (the
one without "UEFI:", often under *Legacy*): most computers from before about 2015 can start
Theos either way. Plugged back into the computer the stick is updated from, a stick being
tried also gives up its own record of the start (`boot/loader.txt`).

## If two lines about "Failed to open ... falling back to default loader" show for two seconds

Nothing is wrong. They're *shim*'s (the Microsoft-signed starter every Theos stick begins
with), on a PC whose own start-up hands it some words it doesn't need: it looks for a
program of that name, doesn't find one, says so for two seconds, and starts Theos as it
would have. It can show on a Dell Latitude E6530 started from its F12 menu, with sticks
made from 29 December 2026 on.

## If it stops with "Something has gone seriously wrong: import_mok_state() failed: Volume Full"

White words on a blue or black screen, with lines above them such as `Could not create
MokListXRT: Volume Full`, before anything of Theos's shows. They're *shim*'s, the
Microsoft-signed starter every Theos stick begins with, and Theos's own boot loader was
never reached. Seen on an ASUS Q524U laptop (28 December 2026), with Secure Boot off as
far as its owner knows: shim stops there whichever way Secure Boot is set. People who have met the
same words with Linux sticks report that it's the computer's record of its own start (kept
for its security chip, the TPM) that's full, not its disk and not the stick, and that shim
gives up when it can't add to it.

**Sticks made from 29 December 2026 on carry a newer shim (16.1), which says the record is
full and goes on.** If these words come from an older stick, make it again, or have its
boot files replaced (`tools/update-stick.sh` with `THEOS_STICK_LOADER=1`). Not yet tried on
the laptop it was seen on. With an older stick, what has been reported to get past it,
neither tried by Theos's maker:

- **Start the stick the older way.** In the computer's setup (F2 on an ASUS as it's switched
  on): Secure Boot off, then "Launch CSM" on; then in the boot menu (Esc on an ASUS) the
  stick's entry **without** "UEFI:". Theos starts by its BIOS loader, and shim isn't used.
- **Or turn the security chip off** in the setup ("PTT", "TPM" or "Security Device
  Support"), and start the stick as before.

**If the computer has Windows on it that matters, find its BitLocker recovery key first**
(a Microsoft account lists it): Windows often locks its drive with that chip and with
Secure Boot, and asks for the key the next time it starts after either is changed. Put the
settings back afterwards and it starts as before.

## If the install button is missing

The **Install Theos here** button only appears when Theos can see the USB stick it started
from. If Drives says it "started from a USB stick it can't reach", try another USB port
(a blue USB 3 port is best), restart, and check again. If no port works, press **F12** and take
a picture of the screen.
