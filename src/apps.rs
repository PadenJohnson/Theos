//! The apps there are, and what Theos knows about each: its name, what it's for (the words
//! the Applications menu's search finds it by), the smallest its window can be. One list for
//! the desktop and for the programs that run separately (`apps/`), which build this file in
//! too (the Guide names apps, and app icons are drawn by which app they are).

#![allow(dead_code)]

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum App {
    Photos,
    PhotoFrame,
    Videos,
    Music,
    SoundEditor,
    Movie,
    Documents,
    Printers,
    Backup,
    Import,
    Files,
    Disks,
    Settings,
    Mines,
    Solitaire,
    FreeCell,
    Sudoku,
    Pinball,
    Shooter,
    Writer,
    Pdf,
    TextEdit,
    Calculator,
    Calendar,
    Paint,
    Books,
    Discover,
    Guide,
    Clock,
    Notes,
    Contacts,
    Mail,
    Recorder,
    Camera,
    Studio,
    Viewer3d,
    Editor3d,
    Lab,
    Bravo,
    Terminal,
    /// A Bravo program of the person's own, in a window of its own.
    Program,
    /// More windows like it: six in all, each for a program that's running or for another
    /// window of one of them (an app written in Bravo may have several).
    Program2,
    Program3,
    Program4,
    Program5,
    Program6,
    /// The Game Studio: a game's level laid out by hand, and played. Written in Bravo
    /// (`apps/bravo/studio.bravo`).
    GameStudio,
    /// Pinch ("A pinch of me"): a cook book of one's own recipes. Written in Bravo
    /// (`apps/bravo/pinch.bravo`).
    Pinch,
}

/// Every app, in the list's order (an app's place here is `app as u16`).
pub const ALL: [App; 48] = [App::Photos, App::PhotoFrame, App::Videos, App::Music, App::SoundEditor, App::Movie, App::Documents, App::Printers, App::Backup, App::Import, App::Files, App::Disks, App::Settings, App::Mines, App::Solitaire, App::FreeCell, App::Sudoku, App::Pinball, App::Shooter, App::Writer, App::Pdf, App::TextEdit, App::Calculator, App::Calendar, App::Paint, App::Books, App::Discover, App::Guide, App::Clock, App::Notes, App::Contacts, App::Mail, App::Recorder, App::Camera, App::Studio, App::Viewer3d, App::Editor3d, App::Lab, App::Bravo, App::Terminal, App::Program, App::Program2, App::Program3, App::Program4, App::Program5, App::Program6, App::GameStudio, App::Pinch];

impl App {
    /// The app at this place in `ALL`.
    pub fn from_index(i: u16) -> Option<App> {
        ALL.get(i as usize).copied()
    }
}

/// The windows for the person's own programs.
pub const PROGRAMS: [App; 6] = [App::Program, App::Program2, App::Program3, App::Program4, App::Program5, App::Program6];

/// The games, in the order the games' program numbers them (`apps/games`).
pub const GAMES: [App; 6] = [App::Mines, App::Solitaire, App::FreeCell, App::Sudoku, App::Pinball, App::Shooter];

impl App {
    pub fn name(self) -> &'static str {
        match self {
            App::Photos => "Photos",
            App::PhotoFrame => "Photo Frame",
            App::Videos => "Videos",
            App::Music => "Music",
            App::SoundEditor => "Sound Editor",
            App::Movie => "Video Editor",
            App::Documents => "Spreadsheets",
            App::Writer => "Writer",
            App::Pdf => "PDF",
            App::TextEdit => "Text Editor",
            App::Calculator => "Calculator",
            App::Viewer3d => "3D Viewer",
            App::Lab => "Experiments",
            App::Editor3d => "3D Editor",
            App::Calendar => "Calendar",
            App::Paint => "Paint",
            App::Books => "Books",
            App::Discover => "Discover",
            App::Printers => "Printers",
            App::Backup => "Backup",
            App::Import => "Import",
            App::Files => "Files",
            App::Disks => "Drives",
            App::Settings => "Settings",
            App::Mines => "Mines",
            App::Solitaire => "Solitaire",
            App::FreeCell => "FreeCell",
            App::Sudoku => "Sudoku",
            App::Pinball => "Neon Grill",
            App::Shooter => "Starbase Breach",
            App::Guide => "Show me how",
            App::Clock => "Clock",
            App::Notes => "Notes",
            App::Contacts => "Contacts",
            App::Mail => "Mail",
            App::Recorder => "Voice Recorder",
            App::Camera => "Camera",
            App::Studio => "Recording Studio",
            App::Bravo => "Bravo",
            App::Terminal => "Terminal",
            App::Program | App::Program2 | App::Program3 | App::Program4 | App::Program5 | App::Program6 => "Program",
            App::GameStudio => "Game Studio",
            App::Pinch => "Pinch",
        }
    }

    /// One of the windows for the person's own programs.
    pub fn is_program(self) -> bool {
        PROGRAMS.contains(&self)
    }


    /// What the app is for, in a few words (the Applications menu shows it for the app the
    /// pointer is on), and more words it can be found by when typing in the menu.
    pub fn about(self) -> (&'static str, &'static str) {
        match self {
            App::Photos => ("See your photos, show a slideshow, bring them in from a phone", "pictures camera album slideshow slide show photo frame import phone webcam selfie bring in"),
            App::PhotoFrame => ("Your photos one after another, full screen", "slideshow slide show"),
            App::Videos => ("Watch your videos and films, and make your own", "movies watch player make a film video editor record the screen recording studio import"),
            App::Music => ("Play your songs and music CDs, and record your voice", "songs cd player audio record voice recorder microphone sound editor edit"),
            App::SoundEditor => ("Cut and tidy up recordings and songs", "audio recording wave"),
            App::Movie => ("Make a film from your photos and videos", "movie film edit"),
            App::Documents => ("Tables of figures: budgets, lists and sums (opens Excel files)", "excel sheet table budget"),
            App::Writer => ("Letters and documents (opens Word files)", "word letter document type"),
            App::Pdf => ("Read and print PDF files", "acrobat document"),
            App::TextEdit => ("Plain text files", "notepad txt"),
            App::Calculator => ("Add up sums, and work out percentages", "sums maths math add"),
            App::Viewer3d => ("Look at 3D models, and make or change them (STL and OBJ files)", "3d model stl obj print printer solid shape editor blender make edit"),
            App::Lab => ("Stir ink into water, play with a pool, watch waves on a beach", "ink water pond pool ripples waves beach rain smoke fluid science play lab"),
            App::Editor3d => ("Make and change 3D models, the way Blender does", "3d model blender make edit modelling modeling sculpt stl obj print cube"),
            App::Calendar => ("Birthdays, appointments and holidays", "dates diary appointment"),
            App::Paint => ("Draw and paint pictures", "draw drawing colour color"),
            App::Books => ("Read e-books", "ebook epub reading"),
            App::Discover => ("Learn about animals, space and much more, with quizzes and stars", "encyclopedia wikipedia vikidia learn look up quiz kids"),
            App::Printers => ("Print, scan, and see how much ink is left", "print scan scanner ink"),
            App::Backup => ("Keep a copy of everything on a USB drive", "copy save safe"),
            App::Import => ("Bring in photos and videos from a camera, phone or USB drive", "camera phone usb sd card"),
            App::Files => ("Your files and drives: this computer, USB sticks, phones", "folders explorer finder documents disks drives storage space"),
            App::Disks => ("Your drives: how full they are, and setting them up", "drive storage space"),
            App::Settings => ("The screen, sound, text size, mouse and everything else", "control panel preferences options"),
            App::Mines => ("Find the hidden mines", "minesweeper game"),
            App::Solitaire => ("The classic card game", "cards patience klondike game"),
            App::FreeCell => ("A card game where every deal can be won", "cards patience game"),
            App::Sudoku => ("Fill the grid with the numbers 1 to 9", "numbers puzzle game"),
            App::Pinball => ("Pinball in a 1950s diner", "pinball game"),
            App::Shooter => ("Fight your way through a space station", "shooter space game"),
            App::Guide => ("Step-by-step help with anything on this computer", "help how guide"),
            App::Clock => ("Alarms, timers and a stopwatch", "alarm timer stopwatch time"),
            App::Notes => ("Quick notes and lists", "note list reminder"),
            App::Contacts => ("Names, phone numbers, addresses and birthdays", "address book phone people"),
            App::Mail => ("Read email you bring on a USB stick, with its attachments", "email e-mail message inbox letter eml mbox"),
            App::Recorder => ("Record your voice, a message or a song, from the microphone", "voice record microphone mic memo"),
            App::Camera => ("Take photos with a webcam or the laptop's camera", "webcam photo selfie picture"),
            App::Studio => ("Record your screen, camera and voice into a video, kept on this computer", "obs screen record recorder capture video tutorial webcam"),
            App::Bravo => ("Write programs of your own in Bravo, and run them", "program programming code coding editor developer language script basic write software ide"),
            App::Terminal => ("Type commands: look through folders, move files, run programs", "command line prompt console shell dos cmd bash commands folders cd dir ls"),
            App::Program | App::Program2 | App::Program3 | App::Program4 | App::Program5 | App::Program6 => ("A program of your own, written in Bravo, in its own window", ""),
            App::GameStudio => ("Make a level for a game: put things in it, move them about, and play it", "game studio level maker make games design blocks balls physics scene play build"),
            App::Pinch => ("A pinch of me: a cook book of your own recipes, with their photos", "recipe recipes cook book cookbook cooking food kitchen ingredients meal dinner baking pinch of me"),
        }
    }

    /// The app this one is part of now, and opened from (it isn't in the Applications menu by
    /// itself): Photo Frame, Camera and Import in Photos ("Slideshow", "Camera", "Bring in
    /// photos"), the Video Editor and the Recording Studio in Videos ("Make a film", "Record
    /// the screen"), the Voice Recorder and the Sound Editor in Music ("Record", "Open in Sound
    /// Editor"), Disks in Files ("Drives"), the 3D Editor in the 3D Viewer ("Edit"), and the
    /// Text Editor, which text files open in.
    pub fn part_of(self) -> Option<App> {
        match self {
            App::PhotoFrame | App::Camera | App::Import => Some(App::Photos),
            App::Movie | App::Studio => Some(App::Videos),
            App::Recorder | App::SoundEditor => Some(App::Music),
            App::Disks => Some(App::Files),
            App::Editor3d => Some(App::Viewer3d),
            App::TextEdit => Some(App::Writer),
            _ => None,
        }
    }

    /// The game this app is, if it's one.
    /// A game: its place among the games (what the games' program is started for, and its
    /// place in `Desktop::games`).
    pub fn game(self) -> Option<usize> {
        GAMES.iter().position(|&g| g == self)
    }
    /// The smallest its window can be made (what's in it still fits and makes sense).
    pub(crate) fn min_size(self) -> (i32, i32) {
        match self {
            App::Calculator => (360, 480),
            App::Editor3d => (1000, 600),
            App::Viewer3d => (1010, 520),
            App::Lab => (1010, 640),
            App::Settings => (760, 460),
            App::Mines | App::Sudoku | App::Solitaire | App::FreeCell => (520, 440),
            App::Pinball | App::Shooter => (480, 400),
            // Long toolbars.
            App::Writer | App::Pdf | App::TextEdit | App::Documents => (820, 520),
            App::Bravo => (1024, 560),
            App::Program | App::Program2 | App::Program3 | App::Program4 | App::Program5 | App::Program6 => (260, 150),
            App::Terminal => (560, 360),
            App::GameStudio => (900, 620),
            App::Pinch => (960, 660),
            App::Movie => (960, 600),
            App::SoundEditor => (920, 560),
            App::Photos | App::Paint => (760, 500),
            App::Videos => (560, 380),
            App::Calendar => (640, 540),
            App::Books => (640, 480),
            App::Discover => (980, 700),
            App::Guide => (720, 560),
            App::Printers => (860, 600),
            App::Clock => (640, 520),
            App::Notes => (640, 440),
            App::Contacts => (680, 520),
            App::Mail => (680, 480),
            App::Recorder => (600, 440),
            App::Camera => (640, 520),
            App::Studio => (1100, 680),
            App::PhotoFrame => (900, 580),
            App::Backup | App::Import | App::Disks | App::Files => (640, 440),
            _ => (600, 400),
        }
    }

    pub(crate) fn placeholder(self) -> [&'static str; 2] {
        match self {
            App::Photos => ["No photos yet.", "Plug in a phone, camera or USB drive, then click Bring in photos."],
            App::Videos => ["No videos yet.", "Plug in a phone, camera or USB drive, then click Bring in videos."],
            App::Documents => ["No documents yet.", "Plug in a USB drive, then open Files to copy them in."],
            App::Printers => ["No printers found.", "Connect a USB printer to this computer."],
            App::Import => ["No USB drives or cameras detected.", "USB support arrives in an upcoming milestone."],
            App::Settings => ["", ""],
            _ => ["", ""],
        }
    }
}
