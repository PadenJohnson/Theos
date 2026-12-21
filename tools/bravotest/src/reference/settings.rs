//! The settings as Theos's kernel read and wrote them in Rust (`src/settings.rs`, until 20
//! December 2026), kept here to hold the Bravo part (`src/parts/settings.bravo`) against. The
//! lists' lengths (and the few values from elsewhere in the kernel) are given (`Lists`), as
//! the kernel gives them to the part.

/// How many choices each list had.
#[derive(Clone, Debug)]
pub struct Lists {
    pub backgrounds: usize,
    pub default_background: usize,
    pub scales: Vec<u32>,
    pub min_w: usize,
    pub min_h: usize,
    pub mice: usize,
    pub savers: usize,
    pub saver_waits: usize,
    pub slide_times: usize,
    pub spellings: usize,
    pub screens: usize,
    pub sides: usize,
    pub aligns: usize,
    pub tones: usize,
    pub nights: usize,
    pub warmths: usize,
    pub sleep_waits: usize,
    pub pointers: usize,
    pub double_clicks: usize,
    pub scrolls: usize,
    pub places: usize,
    pub voices: usize,
    pub speech_speeds: usize,
    pub colours: usize,
    pub magnifiers: usize,
    pub kids_choices: usize,
    pub breaks: usize,
    pub bedtimes: usize,
    pub sound_auto: u32,
    pub no_pin: u32,
    pub kids_default: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub background: usize,
    pub size: usize,
    pub clock24: bool,
    pub show_date: bool,
    pub mouse: usize,
    /// The "install Theos on this computer" notice was shown.
    pub install_notice: bool,
    /// Screensaver: index into SAVERS.
    pub saver: usize,
    pub saver_wait: usize,
    pub slide_time: usize,
    /// Photos in a mixed-up order (else in folder order).
    pub shuffle: bool,
    /// The slideshow and the photo screensaver: the time and date over the photos, the
    /// album's name, and each photo filling the screen (cut to its shape) rather than whole.
    pub slide_clock: bool,
    pub slide_album: bool,
    pub slide_fill: bool,
    /// Spelling: index into spell::CHOICES (English (US), English (UK), off).
    pub spelling: usize,
    /// The resolution the desktop is shown at; (0, 0) = the mode the screen started in.
    pub resolution: (u32, u32),
    /// Two screens: how they're used (SCREENS), which is the main one (0: the screen the PC
    /// starts on, 1: the second), where the second is next to the first (SIDES, as they stand
    /// on the desk, whichever is the main one) and how they line up (0: tops or left edges,
    /// 1: middles, 2: bottoms or right edges).
    pub screens: usize,
    pub main_screen: usize,
    pub side: usize,
    pub align: usize,
    /// The taskbar (dock) on every screen of an extended desktop, not only the main one.
    pub dock_all: bool,
    /// Where sound plays (crate::hda: AUTO, ALL_JACKS or an output's key), and how loud
    /// (percent).
    pub sound_out: u32,
    pub volume: u8,
    /// Bass and treble (indexes into TONE_STEPS), a lift where speech is clearest, and loud
    /// and quiet evened out (`soundfx`).
    pub bass: usize,
    pub treble: usize,
    pub voices: bool,
    pub even: bool,
    /// Night light (NIGHT: off, evenings, always) and how warm (WARMTH); the highlight colour
    /// (0: Theos's blue, 1: picked out of the background).
    pub night: usize,
    pub warmth: usize,
    pub accent: usize,
    /// Move the clock for daylight saving time (US rules), and whether it shows daylight
    /// saving time now (None: not known yet, worked out from the date at the next check).
    pub dst_auto: bool,
    pub dst_on: Option<bool>,
    /// Sleep after this long unused (index into SLEEP_WAIT), and when a laptop's lid closes.
    pub sleep_wait: usize,
    pub lid_sleep: bool,
    /// Deep sleep (memory only kept, almost no battery) where it works, else light sleep.
    pub deep_sleep: bool,
    /// Deep sleep was chosen in Settings (needed where it's new: Intel graphics).
    pub deep_chosen: bool,
    /// A deep sleep is under way (still set at start: it never came back).
    pub deep_pending: bool,
    /// The pointer: how big (POINTER_SIZES), black instead of white, and shaking the mouse
    /// makes it big for a moment.
    pub pointer: usize,
    pub pointer_dark: bool,
    pub shake_find: bool,
    /// Clicks: how long a double-click may take (DOUBLE_CLICK), one click opens things, and a
    /// wobble during a click isn't a drag.
    pub dbl_speed: usize,
    pub one_click: bool,
    pub steady: bool,
    /// The pointer's speed for a mouse and for a touchpad (1..=20, POINTER_SPEEDS), quicker
    /// moves of the mouse going further, and how far the wheel scrolls (SCROLL_SPEEDS).
    pub pointer_speed: u8,
    pub pad_speed: u8,
    pub pointer_accel: bool,
    /// The keyboard's layout (its place in `keys::layout_names()`), and a second one switched to
    /// with Alt+Shift (0: none; else its place plus one).
    pub keyboard: u8,
    pub keyboard2: u8,
    pub scroll: usize,
    /// The refresh rate wanted for monitors Theos switches on itself, in hundredths of a
    /// hertz (0: each monitor's own choice).
    pub refresh: u32,
    /// Where the computer is: a town of `places::places()` (its number plus one; 0: not said),
    /// for sunrise, sunset and the moon.
    pub place: u16,
    /// Reading aloud: the voice (VOICES), how fast (SPEECH_SPEEDS), and notices read out.
    pub voice: usize,
    pub speech_speed: usize,
    pub read_notices: bool,
    /// The natural voice when there is one (a Piper voice in the Voices folder).
    pub natural_voice: bool,
    /// Seeing: colours (COLOURS), all text bold, and the magnifier (MAGNIFIER).
    pub colours: usize,
    pub bold_text: bool,
    pub magnifier: usize,
    /// Kids mode: on, the grown-up PIN (NO_PIN: none yet), and the apps allowed (bits of
    /// KIDS_CHOICES).
    pub kids: bool,
    pub kids_pin: u32,
    pub kids_apps: u32,
    /// Screen time in kids mode: BREAKS and BEDTIMES.
    pub kids_break: usize,
    pub bedtime: usize,
    /// Deep idle states for the processor's cores (`cpu::set_deep_idle`): 0 not tried on
    /// this computer yet, 1 being tried (a start that finds this knows the last try never
    /// got as far as saying it worked), 2 works, 3 leave it off.
    pub deep_idle: u8,
    /// The firmware's deeper idle state, when it lists one (`cpu::DeeperTrial`): 0 not tried
    /// here yet, 1 being tried, 2 works and kept, 3 leave it off, 4 it cost more power here.
    pub deeper_idle: u8,
    /// Devices kept to Theos's memory (`iommu.rs`): 0 not tried here yet, 1 being tried, 2
    /// works, 3 leave it off (a try never finished), 4 a device needed more than it was given.
    pub iommu: u8,
    /// Smaller numbers in drawing (`g3d::post::set_numbers`): 0 automatic (where this
    /// computer is measured to be quicker with them), 1 on, 2 off.
    pub numbers: u8,
    /// The graphics chip's own engines (`intelgt`: the blitter, the video decoder), marked the
    /// same way in the two low bits (0 not tried here yet, 1 being tried, 2 work, 3 leave them
    /// alone); above them, which revision of Theos's engine code the mark is about
    /// (`intelgt::REV`: changed code is tried afresh).
    pub engines: u8,
    /// The local network (printers and scanners in the house; never the internet) is on.
    pub local_network: bool,
}

impl Settings {
    /// First-boot defaults: bigger text on very high-resolution screens.
    pub fn defaults(l: &Lists, screen_w: usize, screen_h: usize) -> Settings {
        let mut s = Settings {
            background: l.default_background,
            size: 0,
            clock24: false,
            show_date: true,
            mouse: 1,
            install_notice: false,
            saver: 0,
            saver_wait: 1,
            slide_time: 1,
            shuffle: true,
            slide_clock: true,
            slide_album: true,
            slide_fill: false,
            spelling: 0,
            resolution: (0, 0),
            screens: 0,
            main_screen: 0,
            side: 1,
            align: 1,
            dock_all: true,
            sound_out: l.sound_auto,
            volume: 100,
            bass: 1,
            treble: 1,
            voices: false,
            even: false,
            night: 0,
            warmth: 1,
            accent: 0,
            dst_auto: true,
            dst_on: None,
            sleep_wait: 3,
            lid_sleep: true,
            deep_sleep: true,
            deep_chosen: false,
            deep_pending: false,
            pointer: 0,
            pointer_dark: false,
            shake_find: true,
            dbl_speed: 0,
            one_click: false,
            steady: true,
            pointer_speed: 10,
            pad_speed: 10,
            pointer_accel: false,
            keyboard: 0,
            keyboard2: 0,
            scroll: 1,
            refresh: 0,
            place: 0,
            voice: 0,
            speech_speed: 1,
            read_notices: false,
            natural_voice: true,
            colours: 0,
            bold_text: false,
            magnifier: 0,
            kids: false,
            kids_pin: l.no_pin,
            kids_apps: l.kids_default,
            kids_break: 0,
            bedtime: 0,
            deep_idle: 0,
            deeper_idle: 0,
            iommu: 0,
            numbers: 0,
            engines: 0,
            local_network: false,
        };
        for i in (0..l.scales.len()).rev() {
            if screen_w >= 2400 && s.size_fits(l, i, screen_w, screen_h) {
                s.size = i;
                break;
            }
        }
        s
    }

    /// Would size `i` leave enough room on this screen?
    pub fn size_fits(&self, l: &Lists, i: usize, screen_w: usize, screen_h: usize) -> bool {
        let s = l.scales[i] as usize;
        screen_w * 2 / s >= l.min_w && screen_h * 2 / s >= l.min_h
    }

    pub fn to_text(&self) -> String {
        let mut t = self.to_text_old();
        t += &format!("pointer={}\npointer_dark={}\nshake_find={}\n", self.pointer, self.pointer_dark as u8, self.shake_find as u8);
        t += &format!("dbl_speed={}\none_click={}\nsteady={}\n", self.dbl_speed, self.one_click as u8, self.steady as u8);
        t += &format!("pointer_speed={}\npad_speed={}\npointer_accel={}\nscroll={}\nrefresh={}\nplace={}\n", self.pointer_speed, self.pad_speed, self.pointer_accel as u8, self.scroll, self.refresh, self.place);
        t += &format!("voice={}\nspeech_speed={}\nread_notices={}\nnatural_voice={}\n", self.voice, self.speech_speed, self.read_notices as u8, self.natural_voice as u8);
        t += &format!("colours={}\nbold_text={}\nmagnifier={}\n", self.colours, self.bold_text as u8, self.magnifier);
        t += &format!("kids={}\nkids_pin={}\nkids_apps={}\n", self.kids as u8, self.kids_pin, self.kids_apps);
        t += &format!("kids_break={}\nbedtime={}\n", self.kids_break, self.bedtime);
        t += &format!("keyboard={}\nkeyboard2={}\n", self.keyboard, self.keyboard2);
        t += &format!("deep_idle={}\ndeeper_idle={}\niommu={}\nengines={}\nnumbers={}\n", self.deep_idle, self.deeper_idle, self.iommu, self.engines, self.numbers);
        t += &format!("local_network={}\n", self.local_network as u8);
        t += &format!("slide_clock={}\nslide_album={}\nslide_fill={}\n", self.slide_clock as u8, self.slide_album as u8, self.slide_fill as u8);
        t += &format!("bass={}\ntreble={}\nvoices={}\neven={}\n", self.bass, self.treble, self.voices as u8, self.even as u8);
        t += &format!("night={}\nwarmth={}\naccent={}\n", self.night, self.warmth, self.accent);
        t
    }

    fn to_text_old(&self) -> String {
        format!(
            "background={}\nsize={}\nclock24={}\nshow_date={}\nmouse={}\ninstall_notice={}\nsaver={}\nsaver_wait={}\nslide_time={}\nshuffle={}\nspelling={}\nresolution={}x{}\nscreens={}\nmain_screen={}\nside={}\nalign={}\ndock_all={}\nsound_out={}\nvolume={}\ndst={}\ndst_on={}\nsleep_wait={}\nlid_sleep={}\ndeep_sleep={}\ndeep_chosen={}\ndeep_pending={}\n",
            self.background, self.size, self.clock24 as u8, self.show_date as u8, self.mouse, self.install_notice as u8, self.saver, self.saver_wait, self.slide_time, self.shuffle as u8, self.spelling, self.resolution.0, self.resolution.1,
            self.screens, self.main_screen, self.side, self.align, self.dock_all as u8, self.sound_out, self.volume,
            self.dst_auto as u8,
            match self.dst_on { Some(true) => 1, Some(false) => 0, None => 2 },
            self.sleep_wait,
            self.lid_sleep as u8,
            self.deep_sleep as u8,
            self.deep_chosen as u8,
            self.deep_pending as u8
        )
    }

    pub fn from_text(l: &Lists, text: &str, screen_w: usize, screen_h: usize) -> Settings {
        let mut s = Settings::defaults(l, screen_w, screen_h);
        // (A Settings.txt from before the finer pointer speeds: its Slow, Normal or Fast.)
        let mut finer = false;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let n: usize = v.trim().parse().unwrap_or(usize::MAX);
            if k.trim() == "resolution" {
                let mut it = v.trim().split('x').map(|p| p.trim().parse::<u32>().unwrap_or(0));
                if let (Some(rw), Some(rh)) = (it.next(), it.next()) {
                    s.resolution = (rw, rh);
                }
                continue;
            }
            match k.trim() {
                "background" if n < l.backgrounds => s.background = n,
                "size" if n < l.scales.len() => s.size = n,
                "clock24" if n <= 1 => s.clock24 = n == 1,
                "show_date" if n <= 1 => s.show_date = n == 1,
                "mouse" if n < l.mice => s.mouse = n,
                "install_notice" if n <= 1 => s.install_notice = n == 1,
                "saver" if n < l.savers => s.saver = n,
                "saver_wait" if n < l.saver_waits => s.saver_wait = n,
                "slide_time" if n < l.slide_times => s.slide_time = n,
                "shuffle" if n <= 1 => s.shuffle = n == 1,
                "slide_clock" if n <= 1 => s.slide_clock = n == 1,
                "slide_album" if n <= 1 => s.slide_album = n == 1,
                "slide_fill" if n <= 1 => s.slide_fill = n == 1,
                "spelling" if n < l.spellings => s.spelling = n,
                "screens" if n < l.screens => s.screens = n,
                "main_screen" if n <= 1 => s.main_screen = n,
                "side" if n < l.sides => s.side = n,
                "align" if n < l.aligns => s.align = n,
                "dock_all" if n <= 1 => s.dock_all = n == 1,
                "sound_out" if n <= u32::MAX as usize => s.sound_out = n as u32,
                "volume" if n <= 100 => s.volume = n as u8,
                "bass" if n < l.tones => s.bass = n,
                "treble" if n < l.tones => s.treble = n,
                "voices" if n <= 1 => s.voices = n == 1,
                "even" if n <= 1 => s.even = n == 1,
                "night" if n < l.nights => s.night = n,
                "warmth" if n < l.warmths => s.warmth = n,
                "accent" if n <= 1 => s.accent = n,
                "dst" if n <= 1 => s.dst_auto = n == 1,
                "dst_on" if n <= 1 => s.dst_on = Some(n == 1),
                "sleep_wait" if n < l.sleep_waits => s.sleep_wait = n,
                "lid_sleep" if n <= 1 => s.lid_sleep = n == 1,
                "deep_sleep" if n <= 1 => s.deep_sleep = n == 1,
                "deep_chosen" if n <= 1 => s.deep_chosen = n == 1,
                "deep_pending" if n <= 1 => s.deep_pending = n == 1,
                "pointer" if n < l.pointers => s.pointer = n,
                "pointer_dark" if n <= 1 => s.pointer_dark = n == 1,
                "shake_find" if n <= 1 => s.shake_find = n == 1,
                "dbl_speed" if n < l.double_clicks => s.dbl_speed = n,
                "one_click" if n <= 1 => s.one_click = n == 1,
                "steady" if n <= 1 => s.steady = n == 1,
                "pointer_speed" if (1..=20).contains(&n) => {
                    s.pointer_speed = n as u8;
                    finer = true;
                }
                "pad_speed" if (1..=20).contains(&n) => s.pad_speed = n as u8,
                "pointer_accel" if n <= 1 => s.pointer_accel = n == 1,
                "keyboard" if n < 250 => s.keyboard = n as u8,
                "keyboard2" if n < 250 => s.keyboard2 = n as u8,
                "scroll" if n < l.scrolls => s.scroll = n,
                "refresh" if n <= 100_000 => s.refresh = n as u32,
                "place" if n <= l.places => s.place = n as u16,
                "voice" if n < l.voices => s.voice = n,
                "speech_speed" if n < l.speech_speeds => s.speech_speed = n,
                "read_notices" if n <= 1 => s.read_notices = n == 1,
                "natural_voice" if n <= 1 => s.natural_voice = n == 1,
                "colours" if n < l.colours => s.colours = n,
                "bold_text" if n <= 1 => s.bold_text = n == 1,
                "magnifier" if n < l.magnifiers => s.magnifier = n,
                "kids" if n <= 1 => s.kids = n == 1,
                "kids_pin" if n <= l.no_pin as usize => s.kids_pin = n as u32,
                "kids_apps" if n < 1 << l.kids_choices => s.kids_apps = n as u32,
                "kids_break" if n < l.breaks => s.kids_break = n,
                "bedtime" if n < l.bedtimes => s.bedtime = n,
                "deep_idle" if n <= 3 => s.deep_idle = n as u8,
                "deeper_idle" if n <= 4 => s.deeper_idle = n as u8,
                "iommu" if n <= 4 => s.iommu = n as u8,
                "numbers" if n <= 2 => s.numbers = n as u8,
                "engines" if n <= 255 => s.engines = n as u8,
                "local_network" => s.local_network = n != 0,
                _ => {}
            }
        }
        if !s.size_fits(l, s.size, screen_w, screen_h) {
            s.size = 0;
        }
        if !finer {
            s.pointer_speed = [6, 10, 14][s.mouse.min(2)];
            s.pad_speed = s.pointer_speed;
        }
        s
    }
}
