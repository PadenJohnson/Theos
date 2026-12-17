//! Discover's topics: what a child might want to learn about, each with the articles to start
//! from. Titles as encyclopedias name their articles; one that isn't in the file at hand is
//! left out (`tools/zimtest topics` shows which are in which file). The first title's first
//! picture is the topic's on the home page.

pub struct Topic {
    pub name: &'static str,
    /// The tile's colour (0xRRGGBB).
    pub color: u32,
    pub titles: &'static [&'static str],
}

pub const TOPICS: [Topic; 13] = [
    Topic {
        name: "Animals",
        color: 0xE8833A,
        titles: &[
            "Lion", "Elephant", "Giraffe", "Tiger", "Dolphin", "Blue whale", "Shark", "Penguin", "Owl", "Eagle", "Butterfly", "Bee", "Ant", "Frog", "Snake", "Crocodile", "Kangaroo", "Giant panda", "Horse", "Dog", "Cat", "Octopus", "Turtle",
            "Spider", "Bat", "Wolf", "Polar bear", "Gorilla", "Zebra", "Camel",
        ],
    },
    Topic {
        name: "Dinosaurs",
        color: 0x5B9A3C,
        titles: &[
            "Triceratops", "Dinosaur", "Tyrannosaurus", "Stegosaurus", "Velociraptor", "Brachiosaurus", "Diplodocus", "Pterosaur", "Archaeopteryx", "Ichthyosaur", "Fossil", "Woolly mammoth", "Extinction", "Paleontology", "Ammonite",
        ],
    },
    Topic {
        name: "Space",
        color: 0x3B4BA8,
        titles: &[
            "Saturn", "Sun", "Moon", "Earth", "Mars", "Jupiter", "Venus", "Mercury (planet)", "Uranus", "Neptune", "Solar System", "Star", "Galaxy", "Milky Way", "Black hole", "Comet", "Astronaut", "International Space Station", "Apollo 11",
            "Telescope",
        ],
    },
    Topic {
        name: "Our planet",
        color: 0x2F8FB8,
        titles: &[
            "Volcano", "Earthquake", "Ocean", "River", "Mountain", "Desert", "Rainforest", "Weather", "Rain", "Rainbow", "Cloud", "Snow", "Tornado", "Glacier", "Continent", "Island", "Climate change", "Water cycle", "Cave", "Coral reef",
        ],
    },
    Topic {
        name: "Plants",
        color: 0x3FA45B,
        titles: &["Sunflower", "Tree", "Flower", "Plant", "Photosynthesis", "Seed", "Rose", "Cactus", "Oak", "Fungus", "Leaf", "Fruit", "Vegetable", "Grass", "Bamboo", "Apple"],
    },
    Topic {
        name: "My body",
        color: 0xD9506A,
        titles: &["Heart", "Human body", "Brain", "Bone", "Skeleton", "Muscle", "Blood", "Lung", "Stomach", "Eye", "Ear", "Tooth", "Skin", "Sleep", "Food", "Hand"],
    },
    Topic {
        name: "Science",
        color: 0x8A55C9,
        titles: &["Rainbow", "Water", "Air", "Electricity", "Magnet", "Light", "Sound", "Gravity", "Energy", "Atom", "Fire", "Ice", "Science", "Chemistry", "Physics", "Biology", "Mathematics", "Microscope"],
    },
    Topic {
        name: "Machines",
        color: 0x6C7A89,
        titles: &[
            "Steam locomotive", "Wheel", "Car", "Train", "Airplane", "Ship", "Bicycle", "Rocket", "Robot", "Computer", "Telephone", "Television", "Internet", "Incandescent light bulb", "Printing press", "Steam engine", "Clock",
            "Helicopter",
        ],
    },
    Topic {
        name: "Long ago",
        color: 0xB8863B,
        titles: &[
            "Great Pyramid of Giza", "Ancient Egypt", "Ancient Greece", "Ancient Rome", "Vikings", "Knight", "Castle", "Middle Ages", "Stone Age", "Mummy", "Pharaoh", "Samurai", "Great Wall of China", "Aztecs", "Inca Empire", "Christopher Columbus",
        ],
    },
    Topic {
        name: "Famous people",
        color: 0xC2416B,
        titles: &[
            "Albert Einstein", "Marie Curie", "Isaac Newton", "Leonardo da Vinci", "Wolfgang Amadeus Mozart", "William Shakespeare", "Charles Darwin", "Galileo Galilei", "Neil Armstrong", "Martin Luther King Jr.", "Nelson Mandela",
            "Abraham Lincoln", "Helen Keller", "Florence Nightingale", "Amelia Earhart", "Thomas Edison",
        ],
    },
    Topic {
        name: "Countries",
        color: 0x1F9A8A,
        titles: &[
            "Earth", "Africa", "Asia", "Europe", "North America", "South America", "Australia", "Antarctica", "Japan", "China", "India", "Brazil", "Egypt", "France", "Mexico", "Canada", "Kenya", "United Kingdom", "United States",
        ],
    },
    Topic {
        name: "Art and music",
        color: 0xD65BB3,
        titles: &[
            "Mona Lisa", "Music", "Piano", "Guitar", "Violin", "Drum", "Painting", "Drawing", "Sculpture", "Dance", "Orchestra", "Song", "Theatre", "Vincent van Gogh", "Ludwig van Beethoven", "Pablo Picasso",
        ],
    },
    Topic {
        name: "Sports",
        color: 0xE0A21E,
        titles: &["Association football", "Basketball", "Tennis", "Swimming", "Olympic Games", "Chess", "Baseball", "Cricket", "Running", "Skiing", "Gymnastics", "Volleyball", "Ice hockey", "Cycling", "Skateboarding"],
    },
];
