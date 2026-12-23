//! The sounds Lookout can choose from (Live 12 Lite's own library, by the browser's folders) and
//! how it chooses: by the part's job, how the chords are played, the mood, what the genre is made
//! of, what the other parts already play and what recent takes used. Character is read from the
//! preset's name; nobody has listened to all of these for it.
//!
//! Left out on purpose: presets that play a whole chord from one key (they'd stack chords on
//! chords), patterns that run by themselves (arps), effects, and MPE presets.

use crate::producer::Style;
use crate::theory::Rand;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Bass,
    Brass,
    Pluck,
    Mallet,
    Pad,
    Keys,
    Strings,
    SynthKeys,
    Lead,
    Wind,
    Kit,
}
use Family::*;

#[rustfmt::skip]
const LIBRARY: &[(Family, &[&str])] = &[
    (Bass, &[
        "808 BNYX Stopper", "808 Drifter", "808 Pure", "808 Selector Rack", "808 Slapping", "Abel Bass", "AG Bass", "Airfare Bass", "Analog Bass", "B Bass",
        "B Seven Bass", "Basic 303 Bass", "Basic Analog Bass", "Basic Electric Drive Bass", "Basic Fanatik Bass", "Basic Fine Line Bass",
        "Basic FM House Bass", "Basic Jupo Bass", "Basic Mello Bass", "Basic Organ Bass", "Basic Reese Bass", "Basic Saturated Bass", "Basic Saw Bass",
        "Basic Shape Bass", "Basic Sub Boom", "Basic Sub Sine", "Basic Sync Bass", "Basic Trigger Bass", "Basic Wash Bass", "Bit Growl Bass", "Bitbass",
        "Blurred Bass", "Body Bass", "Bonfire Bass", "Bounce Bass", "Burned Bass", "Caustic Bass", "Climb The Ladder", "Clob Bass", "Complex Cletter Bass",
        "Complex Grunge Bass", "Complex Gut Kicked Bass", "Complex Neurologist Bass", "Complex Reese Bass", "Corrosive Bass", "Dark Bass", "Deep Bass",
        "Drive Bass", "Dub Techno Bass", "Dub Wob Bass", "Electric Bass Raw", "Electric Bass Soft", "Esperienza Bass", "Fat Leather Bass", "Fat Square Bass",
        "Fifth Bass", "Floot Bass", "FM Choke Bass", "FM Deep Bass", "FM Knock Bass", "FM Motor City", "FM Pluck Bass", "FM Space Ball", "Formant Bass",
        "Glass Stomper Bass", "Go Bass", "Grimer Bass", "Hammer Bass", "Harsh Computer Bass", "Hello Bass", "Hip-Hop Sub Bass", "Humonger Bass",
        "Hybrid Bass", "Intense Pluck Bass", "Jarble Disto Bass", "JX Chorus Bass", "Kind Bass", "Log Drum", "Low Vintage Bass", "Malicious Bass",
        "Mini 1 OSC Bass", "Mini 2 OSC Solo Bass", "Mini 3 OSC Bass", "Mini 3 OSC Xectro Bass", "Mondo Star Bass", "Muugy Bass", "Noise Bass",
        "Not Enough Bass", "Ominous Thud", "Optimo Time Bass", "Overtone Bass", "Piano Bass", "Pixelated Bass", "Plain Bass", "Reese Bass Filtered",
        "Reese Classic", "Reese Filtered", "Reese Odysssey", "Ride Pluck Bass", "Rose Bass", "Round Pluck Bass", "Saturated Bass", "Screech Lead Bass",
        "Seventy Two Bass", "Simpleton Bass", "Singularity Bass", "Skanker Bass", "Sol Bass", "Space Session", "Static Bass", "Stretch Bass", "Sub 808 Bass",
        "Sub 808 Pitch Boom", "Sub Cave Bass", "Sub Drive", "Sub L8LY", "Sub Mellow", "Sub Shaped", "Sub Stomach", "Sub Sub Bass", "Synth Pick Bass",
        "Synth Pluck Bass", "Synth Pop Bass", "Synthetic Kick Bass", "Talking 808 Bass", "The Beat Of History", "Thermal Runway Bass", "Thick Bass",
        "Throat Bass", "Tubular Bass", "Upright Bass", "Vintage Chorus Bass", "Womp Bass", "Wonk Bass", "Wub Bass"
    ]),
    (Brass, &[
        "Ac Flugelhorn", "Alpha Brass Affair", "Analog Jungle", "Analog Sparkle", "Basic FM Brass", "Basic Silk Horns", "Basic Synth Brass",
        "Block Minor Brass", "Drop Brass", "Duality Brass", "Four Brass", "Horns Mellow", "Instant Parade", "Meneo Velo", "Moody Fanfare", "Neo Jab",
        "Plate Stab", "Poly Synth Brass", "Prime Brass", "Quadra Brass", "Retro Deluxe", "Slider Brass", "Soft Stereo Brass", "Some Trumpets", "Swell Brass",
        "Transilvania Brass", "Vanguard Brass", "Woozy Brass"
    ]),
    (Pluck, &[
        "Atmo Pluck", "Axe Of Velvet", "Basic Flange Harp", "Basic Guzheng", "Basic Nylon Concerto Guitar", "Basic Radar Pluck", "Basic Shamisen",
        "Basic Vintage Pluck", "Berimbau", "Big Floor Stab", "Bridge Pluck", "Chirp Pluck", "Classic Fifth Pluck", "Condo", "Deep Pluck", "Dobro",
        "Drippy Cave Pluck", "Drubb Stabs", "Falter Pluck", "Floomery Pluck", "FM Four Pluck", "FM Pluck Guitar", "Generation Pluck", "Glacial Tolerance",
        "Glass Guitar", "Glass Pluck", "Guit Layter", "Guitar Acoustic", "Guitar Electric Clean", "Guitar Electric Muted", "Guitar Jazz Muted",
        "Harp Concert", "House Stab", "Ionosphere Guitar", "Kanun", "Karplus-Strong Plucks", "Kyoto Guitar", "Kyoto Pluck", "Lift Delay Pluck",
        "Lost in Plucks", "Lyre Albany", "Membrane Pluck", "Metallic Noise Pluck", "Miami Pluck", "Mod Amp Sine Bleep", "Mouse Pluck", "Multi Saw Pluck",
        "Mutation Pluck", "Ocean Pluck", "Oscillation Guitar", "Palm Guitar", "Perc Pluck", "Point Pluck", "Powder Pluck", "Shimmer Pluck", "Simple Pluck",
        "Sitar", "Snappy Pluck", "Soft Attention", "Sponge House", "Square Pluck", "Stab Big Room", "Stab Dense", "Stab Ibiza", "Stab Proga", "Stadium Pluck",
        "Subtle Look Pluck", "Synth Harp", "Synth Koto", "Thumb Piano Tiny", "Trinidad Plucks", "Tube Lead Pluck", "Vector Connector", "Water Pluck",
        "With Twelve", "Zonk Pluck"
    ]),
    (Mallet, &[
        "Ambient Computer Bell", "Analog Chime", "Balsam Gamelan", "Basic Analog Chime", "Basic Bells", "Basic Bright Marimba", "Basic Brushed Bells",
        "Basic FM Bells", "Basic Mallet", "Bell and Swell", "Bell Away", "Bell Variations", "Bell Wave", "Celeste", "Ceramic Bowl", "Ceramic Tiles",
        "Church Bell", "Corrosion Bells", "Cycle Chimes", "Digi Bells", "Dusty Bells", "Echo Bells", "Ethereal Brushed Bells", "Fake Phone",
        "Faux Microtonal Glass Mallet", "Fear Gong", "Gritty Bells", "Hickory Bells", "Island Bells", "Island Pans", "Majestic FM Bells", "Marimba Concert",
        "Marimba Maple", "Mellow Bells", "Metropolis Bells", "Nostalgic VHS Bells", "Obelisk Bells", "Orbit Mallets", "Outland Bells", "Plastic Toy",
        "Product Bells", "Queen Pans", "Ranger Bells", "Rubber Bell", "Spetses Bell", "Steel Pan", "Summer Time", "Sunken Bells", "Synthetic Xylophone",
        "Tin Bell", "Toy Xylophone", "Tubular FM Bells", "Vibraphone", "Water Bells"
    ]),
    (Pad, &[
        "Abilene Winter Pad", "After Glow Pad", "Airport Pad", "Awakening Pad", "Basic Brass Pad", "Basic Digi Pad", "Basic Mellow Pad", "Basic Saw Pad",
        "Bell Pad", "Bloom Pad", "Boxed Pad", "Bronto Pad", "Casino Blips Pad", "Cave Talkers Pad", "Celestial Pad", "Chimes and Bow Pad", "Chip Breeze",
        "Choir Pad Avalon", "Classic Ensemble Pad", "Coffee Leaf", "Complex Amp Pad", "Covalent Theorem Pad", "Dark Corner Pad", "Dark Poly Pad",
        "Dark Swell Pad", "Daysleeper Swells Pad", "Detuned Square", "Digi Noise Choir", "Dojo Sky Pad", "Drapes Pad", "Dreamlike Motif Bells", "Drift Pad",
        "Dub Striker", "Dunkel Pad", "Echo Moved Pad", "Echo Pad", "Flutter Pad", "FM Cassini Pad", "Foglie Pad", "Format World", "Freudian Pad",
        "Frozen Rings Pad", "Gentle Pulse Pad", "Goddess Flight Pad", "Hallowed Pad", "Haven Pad", "Hera Pad", "Hit Slide Pad", "Inclement Drone Pad",
        "Ion Afterburn Pad", "Jarble Ambience Pad", "Ladybird Pad", "Light Frost", "Lo-Fi Reso Pad", "Marble Pad", "Mello Patience", "Metal Pad",
        "Metallic Flutter Pad", "Metallic Swell Pad", "Mindgrowth", "Modular Organ Pad", "Monday Morning", "Morning Chorus Pad", "Mourning Stories Pad",
        "Moving Pictures Pad", "Perception Pad", "Phase Riser Pad", "Phasing Bell Pad", "Pluck Pad", "PPP Pad", "Rectangular Bliss", "Rising Fog Pad",
        "Ruggine Pad", "Sandman Pad", "Scape Shape Pad", "Scream Shim Pad", "Screech Pad", "Sea Pad", "Shark Pad", "Sharp Edge", "Shocker Swell", "Shy Guy",
        "Silky Sheen Pad", "Sitar Soundtrack Pad", "Slow Drown Pad", "Soundtrack Lore Pad", "Space Blip Pad", "Spectral Movement Pad", "Star Talk Pad",
        "Stars Pad", "Starshower Pad", "Stencil Pad", "Stratus Formation", "Super Bloom", "Sweeper Saege Pad", "Sweet Tooth", "Swimming Pool", "Synorch Pad",
        "Synth on Screen", "Thicket Wail Pad", "Transcending Pluck Pad", "Tree Branches", "Tube Step Pad", "Van The Man Pad", "Vapor Chimes Pad",
        "Vapor Trails", "Vaporesque Pad", "VHS Dreams", "Vibrato Pad", "Vista Cruiser", "Voicelike Pad", "Wailing Poly Pad", "Warm Analog Pad",
        "Warm Bubbly Pad", "Wave Pad", "Wet Air Pad", "Yin Yang"
    ]),
    (Keys, &[
        "Ac Piano Upright", "Bellatine", "Childhood Home Piano", "Clav Anvil", "Clav Rebel Musak", "Clav Variations", "E-Piano Basic", "E-Piano Cheap",
        "E-Piano Classic", "E-Piano Crep Slide", "E-Piano Detuned", "E-Piano Faceplant", "E-Piano Floating", "E-Piano Light", "E-Piano Moody",
        "E-Piano Old School", "E-Piano Rhodish", "E-Piano Roads", "E-Piano Rusty", "E-Piano Straight", "E-Piano Synth", "E-Piano Wurli",
        "FM Piano Bright Tines", "FM Piano Classic", "Grand Piano Single Sample", "Grand Piano", "Harmonium Synth", "Harpsichord", "Kuti Keys", "Music Box",
        "Organ Analog", "Organ Angry", "Organ Bandstand", "Organ Dynamic", "Organ Funky", "Organ Ghost", "Organ House", "Organ Klick", "Organ LoFi",
        "Organ Plus Synth", "Organ Plush", "Organ Rough", "Organ Transistor Series", "Paddles Out", "Synth Piano", "Transistor Reeds"
    ]),
    (Strings, &[
        "Ac Strings Orch", "Ac Strings Pizz Basic", "Ac Strings Pizz Oct", "Ac Strings Pizz Stage", "Basic Jun Strings", "Cruiser Strings",
        "Darkened Strings", "Drama Synth", "Evangelis Strings", "Feedback Bow", "M Tron Strings", "Magnetic Strings", "Metallic Strings", "Off World Strings",
        "Pitch Rise Strings", "Razor Strings", "Second Stellar Strings", "Slow Roll Strings", "Star Dust Strings", "String Machine",
        "Synthetic Choir Strings", "Synthetic Strings"
    ]),
    (SynthKeys, &[
        "80s Tape", "Abyss Keys", "Analog Emulation Keys", "Analog Piano", "Ancient Dream", "Angelina", "Arcade Keys", "Arcade Split", "Ashburn Funk Keys",
        "Atlas Keys", "Autumn Grifter", "Basic Bell Keys", "Basic Electronic Keys", "Basic Pluck Keys", "Basic Saw Dirty", "Basic Saw Large",
        "Basic Sine Keys", "Basic Square", "Basic Tape Keys", "Basic Teared Down Keys", "Basic Trip Keys", "Beating Vibraphone", "Belleville Keys",
        "Bright Square", "Broken Token", "Canadian Keys", "Cars In The 80s Keys", "Cathedral Keys", "Childhood Keys", "Complex Morphed Keys", "Contact Keys",
        "Dance Keys", "Dark Sky Keys", "Delta Polylogue", "Digital Dawn Keys", "Distant Dream", "Double Take Keys", "Dream Keys", "Evolve Organ", "Exo Keys",
        "Faded Keys", "Fake Whirlie", "Fez Keys", "Floom", "Fluttering North", "Fuzzy Analog Keys", "Galleon Pianola", "Gentle Sixty", "Gliss Keys",
        "Glitter Keys", "Harmonic Slide", "House Play", "Hyaline Mentality Keys", "Keynell", "Koleko Plux Keys", "La String Machine", "Light Electro",
        "Light Keys", "Little Synth Piano", "Maverick Keys", "Mellow Sine Keys", "Mellow Tine Keys", "Modded Keys", "Night Crystal", "Numan Keystrike",
        "OK Corral Keys", "Orange Sky Keys", "Orbit Ray", "Oregon Trail", "Organ Mutations", "Particles Keys", "Peculiar Galaxy Keys", "Phase Keys",
        "Pointastic Keys", "Primaneve Keys", "Rectangular Bliss", "Retro Bell Keys", "Reverberant Keys", "Rezowire", "Saw Echo Keys", "Shapemod Keys",
        "Shy LoFi Keys", "Slip Sliding", "Spheric Keys", "Stars Keys", "Stereo Saw", "Suburban Keys", "Synth Marimba", "Tape Beast Keys", "Tiny Echoes",
        "Tree Line", "Twisted Keys", "Vintage Saw Keys", "Wah Synth Organ", "Warm Saw Keys", "X-Square Keys"
    ]),
    (Lead, &[
        "Acceleration Lead", "Analog Stab Lead", "Apple Solo", "Badass Lead", "Ballroom Blues", "Basic Glide Lead", "Basic OG Lead", "Basic Peak Lead",
        "Basic Retro Lead", "Basic Sine Drive Lead", "Basic Waves Lead", "Basic Wind Lead", "Bottle Blower", "Brainsticker", "Burrow Lead", "Chiptune Dream",
        "Chrome Frame", "Clara Lead", "Classic Club Saw", "Complex Rotor Lead", "Crunch Arcade", "Dense Lead", "Dialogue Lead", "Disto Lead", "Doublette",
        "Dreamscape Lead", "Drifting Interferences", "Dusty Lead", "Euphoria Lead", "Filtered Sync Lead", "Flint Blaster", "Floppy Disc Lead",
        "Formaggio Lead", "Freak Bounce Lead", "Game Console", "Grime Lead", "Hardcastle Solo", "Homebound Lead", "Horn Lead", "Hubus Lead", "Kentucky Lead",
        "Lead Thing", "Mega Saw", "Mirror Girl", "Mod Saw Lead", "Moving Square", "Musette Lead", "Nature Lead", "Noise Sweep Lead", "Parade Saw Lead",
        "Power Surge", "Purple Lead", "Rave Lead", "Reed Synth", "Ring Modular Lead", "Robot Lead", "Rogue Mischief Lead", "Rogue", "Rusty Lead",
        "Sauce Lead", "Saw Peak", "Saw Sweep", "Smores Lead", "Soover Lead", "Sparkle Lead", "Subterranea Lead", "Super Soover Lead", "Superstring Lead",
        "Sweet Lead", "Swirl Lead", "Sync Electrik Lead", "Synchro Lead", "Syripples Lead", "Tech Lead", "The Sword Saint", "Theremin Whistle", "Tunnel Lead",
        "UK Siren Lead", "Utah Lead", "Wedding Lead"
    ]),
    (Wind, &[
        "Basic Synth Flute", "Clay Flute", "Indian Flute", "Synthetic Flute", "Vacuum Flute"
    ]),
    (Kit, &[
        "505 Core Kit", "606 Core Kit", "707 Core Kit", "808 Core Kit", "909 Core Kit", "Acuff Kit", "AG Techno Kit", "Ahlimba Kit", "Akustichord Kit",
        "Alert Kit", "Atom Kit", "Battu Kit", "Beard Kit", "Beastly Kit", "Bimini 828 Kit", "Bird Kit", "BNYX Boot Kit", "Boom Bap Kit", "Borja Kit",
        "C78 Core Kit", "Cage Kit", "Caption Kit", "Cardboard Kit", "Cashon Kit", "Cheetah Kit", "Chicago Kit", "Chromatone Kit", "Citizen Drop Kit",
        "Clint West Kit", "Clockwork Kit", "Coma Kit", "Combine Kit", "Control Kit", "Coral Kit", "Cortex Kit", "Corvaire Kit", "Count In Kit", "Crisp Kit",
        "Crushed Ice Kit", "Crystal Clear Kit", "Cutlass Kit", "Dancehall 80s Kit", "Datai Kit", "DECAP DTK 1 Kit", "DECAP DTK 2 Kit", "DECAP DTK 3 Kit",
        "DMX Core Kit", "Driller Kit", "Drum Machine Selector Kit", "Dry Session Kit", "ER Core Kit", "Fabrik Kit", "Feat Pete Kit", "Fixation Kit",
        "Flares Kit", "Focus Kit", "Formaggio 1 Kit", "Formaggio 2 Kit", "Four AM Kit", "Frantik Kit", "Garage Kit", "Gen Purpose Kit", "Glas Kit",
        "Glide Kit", "Golden Kit", "Grain Slap Kit", "Grit Life Kit", "Halfstep Kit", "Heritage Kit", "Hot Rod Kit", "Ichor Kit", "Ironman Kit", "Jarble Kit",
        "Kinky Kit", "Late Nite Kit", "Lay Down Kit", "LD Core Kit", "LDre Cafe Kit", "LDre Cozy Kit", "LDre Mellow Kit", "Lo-Fi Tech Kit", "Loaded Kit",
        "Lunacy Kit", "Lycra Kit", "Mad Mollusc Kit", "Mad Skill Kit", "Melt Kit", "Morning Driver Kit", "Mt Dill Kit", "Oracle Cohiba Kit",
        "Oracle Dirty Work Kit", "Oracle Electric Flankers Kit", "Oracle Halo Dust Kit", "Patience Kit", "Perc Kitchen Kit", "Perc Tamuz Kit",
        "Percussion Core Kit", "Percussion Spirit Kit", "Planet Kit", "Plymouth Kit", "Product Kit", "Quark Kit", "Railway Kit", "Rattle Kit", "Reliance Kit",
        "Riddim Rager Kit", "Rushmore Kit", "Selectah Kit", "Sensor Kit", "Slackjaw Kit", "So Future Kit", "Source Kit", "Stark Kit", "Sticks Kit",
        "Stratus Rise Kit", "Street Mind Kit", "Strutter Kit", "Subtle Electronics Kit", "Swan Song Kit", "Taka School Kit", "Taka Spike Kit",
        "Taka Vibe Kit", "Tamuz Kit", "Taxi Kit", "That Feel Kit", "Thicket Kit", "Trancil Exit Kit", "Unseen Kit", "Vibrance Kit", "Viral Kit",
        "Warehouse Stutter Kit", "Yakiman Kit"
    ]),
];

/// What a preset's name says about it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Traits {
    /// -1 dark, 1 bright
    pub light: i8,
    /// -1 soft, 1 hard
    pub force: i8,
    /// a played instrument (or a sample of one), not a synth
    pub real: bool,
    /// machines and keys of the 70s and 80s
    pub retro: bool,
    /// dusty, taped, detuned
    pub worn: bool,
    /// -1 dies away at once, 1 holds as long as the key
    pub hold: i8,
}

pub fn traits(name: &str, family: Family) -> Traits {
    let n = name.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| n.contains(x));
    let light = if has(&["dark", "deep", "sub", "night", "mourning", "ominous", "malicious", "ghost", "evil", "dunkel", "fear", "sunken", "abyss", "low ", "drone", "hallowed", "grim"]) {
        -1
    } else if has(&["bright", "light", "glass", "shimmer", "sparkle", "star", "sun", "glitter", "crystal", "bell", "celest", "sweet", "dream", "awakening", "music box", "toy", "island"]) {
        1
    } else {
        0
    };
    let force = if has(&["disto", "drive", "hard", "harsh", "crunch", "screech", "scream", "caustic", "corrosive", "burned", "dirty", "angry", "growl", "hammer", "metal", "razor", "badass", "blaster", "saturated", "rave", "hoover", "industrial", "ironman", "driller", "beastly", "power", "sync", "mega", "neuro", "noise", "gritty"]) {
        1
    } else if has(&["soft", "mellow", "gentle", "warm", "silk", "sine", "moody", "cozy", "quiet", "slow", "floating", "drift", "bloom", "plush", "childhood", "mindful", "subtle", "cafe", "late nite", "felt", "airy", "wet air"]) {
        -1
    } else {
        0
    };
    let real = !has(&["synth", "analog", "fm ", "e-piano synth", "electronic"])
        && (has(&["ac ", "acoustic", "upright", "grand piano", "childhood home", "electric bass", "e-piano", "organ", "harp", "guitar", "marimba", "vibraphone", "steel pan", "music box", "clav ", "kalimba", "thumb piano", "nylon", "sitar", "dobro", "kanun", "lyre", "koto", "shamisen", "guzheng", "berimbau", "trumpets", "horns mellow", "dry session", "percussion core", "church bell", "tin bell", "celeste", "toy xylophone", "flute", "gamelan", "boom bap", "heritage", "sticks kit"]));
    let retro = has(&["808", "909", "707", "606", "505", "c78", "dmx", "ld core", "80s", "retro", "vintage", "jup", "jun ", "jx", "mini ", "string machine", "m tron", "evangelis", "numan", "vhs", "analog", "rhodish", "roads", "wurli", "transistor", "cars in", "old school", "seventy", "sixty"]);
    let worn = has(&["dust", "lofi", "lo-fi", "tape", "vhs", "rust", "faded", "vinyl", "broken", "old ", "childhood", "vintage", "detuned", "cheap", "worn", "wobble", "woozy", "flutter", "warp", "upright", "cardboard", "vapor", "nostalgic", "memory"]);
    let hold = match family {
        Pluck | Mallet | Kit => -1,
        _ if has(&["stab", "pluck", "pizz", "pick", "knock"]) => -1,
        Pad | Strings | Brass | Wind | Lead => 1,
        Keys if has(&["organ", "harmonium"]) => 1,
        _ => 0,
    };
    Traits { light, force, real, retro, worn, hold }
}

/// Every sound, the families taking turns, so listening to part of the list covers them all.
pub fn by_turns() -> Vec<(&'static str, Family)> {
    let longest = LIBRARY.iter().map(|x| x.1.len()).max().unwrap_or(0);
    let mut out: Vec<(&'static str, Family)> = Vec::new();
    for i in 0..longest {
        for (f, ns) in LIBRARY {
            if let Some(n) = ns.get(i).filter(|n| !out.iter().any(|o| o.0 == **n)) {
                out.push((n, *f));
            }
        }
    }
    out
}

pub fn family(name: &str) -> Option<Family> {
    LIBRARY.iter().find(|(_, ns)| ns.iter().any(|n| n.eq_ignore_ascii_case(name))).map(|x| x.0)
}

/// Does one key of this preset already play a chord? Going by its name.
pub fn plays_chords(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with("chord ") || n.ends_with(" chord") || n.contains("cmaj7") || n.contains("cmin")
}

/// What the choice depends on.
pub struct Ask<'a> {
    pub style: Style,
    pub dark: i8,
    pub energy: i8,
    pub wabi: bool,
    /// the chords are short hits, not held
    pub stabs: bool,
    /// the genre's own instruments (its reference point for played or electronic)
    pub genre: &'a [&'a str],
    /// the bass line (`bass::LINES`)
    pub bass: u8,
    /// names used in recent takes
    pub used: &'a [String],
    /// what the sounds measured like
    pub ears: &'a crate::ears::Ears,
    /// what you have liked
    pub taste: &'a crate::taste::Taste,
}

/// Every sound with its traits, read once.
fn library() -> &'static [(&'static str, Family, Traits)] {
    static ALL: std::sync::OnceLock<Vec<(&'static str, Family, Traits)>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| LIBRARY.iter().flat_map(|(f, ns)| ns.iter().map(move |n| (*n, *f, traits(n, *f)))).collect())
}

/// What a bass line asks of its sound: long notes need one that moves by itself, an acid line a
/// filter that squeals, a log drum the drum.
pub fn plays_line(name: &str, line: u8) -> f32 {
    use crate::bass::{ACID, LOG, REESE, SLIDE, WARP, WOBBLE};
    let n = name.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| n.contains(x));
    let wanted: &[&str] = match line {
        REESE | WARP => &["reese", "growl", "neurolog", "morphed", "wash", "chorus", "formant", "throat", "stretch"],
        WOBBLE => &["wob", "wub", "womp", "wonk", "growl", "talking", "throat", "formant"],
        SLIDE => &["808", "glide", "slid"],
        ACID => &["303", "acid", "rezo", "sync"],
        LOG => &["log drum", "knock"],
        _ => return 0.0,
    };
    if has(wanted) {
        3.0
    } else if matches!(line, REESE | WARP | WOBBLE) && has(&["pluck", "pick", "slap", "knock", "upright", "piano"]) {
        -3.0
    } else {
        0.0
    }
}

/// How well a sound suits a part, given the parts chosen before it.
fn fit(name: &str, fam: Family, t: Traits, part: &str, a: &Ask, real_genre: bool, band: &[(&str, Family, Traits, String)]) -> f32 {
    use Style::*;
    let mut s = 0.0f32;
    // the job: which families do it, and how naturally
    s += match (part, fam) {
        ("drums", Kit) | ("bass", Bass) => 3.0,
        ("chords", Keys | Pad) => 3.0,
        ("chords", Strings | SynthKeys) => 2.5,
        ("chords", Pluck | Brass) if a.stabs => 2.0,
        ("chords", Pluck) if t.real => 1.5,
        ("lead", Lead) => if matches!(a.style, Lofi | Ambient | HipHop) { 1.0 } else { 3.0 },
        ("lead", Mallet | Pluck | Wind) => 2.5,
        // a brass hook over a club beat is a joke unless somebody asks for it
        ("lead", Brass) if crate::theory::dance(a.style) => -2.0,
        ("lead", Keys | Brass | SynthKeys) => 1.8,
        ("lead", Strings) => 1.2,
        _ => return f32::MIN,
    };
    // played or electronic: keep to one world, taken from the genre or the style
    let wants_real = if a.genre.is_empty() { matches!(a.style, Lofi | HipHop | Pop | Ambient) } else { real_genre };
    s += match (t.real, wants_real) {
        (true, true) => 1.5,
        (true, false) => if matches!(a.style, House | Trap | HipHop) { 0.0 } else { -1.5 },
        (false, true) => if a.genre.is_empty() { 0.0 } else { -3.0 },
        (false, false) => 0.5,
    };
    // mood
    s += (t.light * -a.dark.signum()) as f32 * if a.dark == 0 { 0.0 } else { 1.2 };
    let push = match a.style {
        Industrial | Ebm | DarkTechno => 1,
        Trap | Jungle if part == "bass" => 1,
        Ambient | Lofi => -1,
        _ => a.energy.signum(),
    };
    s += (t.force * push) as f32 * 1.3 - if t.force == 1 && push <= 0 { 1.0 } else { 0.0 };
    if matches!(a.style, Synthwave | Darkwave) && t.retro {
        s += 1.5;
    }
    if a.wabi {
        s += if t.worn { 2.5 } else if t.force == 1 { -1.5 } else { 0.0 };
    }
    // how it's played: held chords need a sound that holds, stabs one that lets go
    if part == "chords" {
        s += if a.stabs { -1.2 * t.hold as f32 } else { 1.2 * t.hold as f32 };
    }
    // a sweep is an effect: a tune gets lost in it
    if part == "lead" && ["noise", "sweep"].iter().any(|w| name.to_lowercase().contains(w)) {
        s -= 5.0;
    }
    if part == "bass" {
        s += plays_line(name, a.bass);
    }
    // the rest of the band: a melody over pads should speak, over stabs it can sing; two parts
    // from one family blur together
    for (other, of, ot, sound) in band {
        if *other == "chords" && part == "lead" {
            s -= (t.hold * ot.hold) as f32 * 1.2;
            if *of == fam {
                s -= 2.0;
            }
        }
        if sound.eq_ignore_ascii_case(name) {
            s -= 6.0;
        }
    }
    // a dance floor with no kick is no dance floor
    if part == "drums" && matches!(a.style, House | DarkTechno | Ebm) && ["505 Core Kit", "606 Core Kit", "Halfstep Kit"].contains(&name) {
        s -= 8.0;
    }
    // a sound that takes its time is gone before a short note lets it be heard
    let slow = a.ears.heard.get(name).map(|p| p.attack).unwrap_or(0.0);
    if part == "chords" && a.stabs && slow > 100.0 || (part == "bass" || part == "lead") && slow > 200.0 {
        s -= 5.0;
    }
    if a.used.iter().any(|u| u.eq_ignore_ascii_case(name)) {
        s -= 3.0;
    }
    s
}

/// Choose a sound for a part. `known` are the style's hand-picked ones: they get a head start,
/// the whole library competes. The best fit doesn't always win, or every take would sound alike.
pub fn choose(part: &str, a: &Ask, known: &[&str], band: &[(&str, String)], r: &mut Rand) -> Option<&'static str> {
    // a kit's name says little about it, so the hand-picked ones lead further there
    let head = if part == "drums" { 3.0 } else { 1.5 };
    let real_genre = a.genre.iter().filter(|g| family(g).is_some_and(|f| traits(g, f).real)).count() * 2 >= a.genre.len().max(1);
    let band: Vec<(&str, Family, Traits, String)> = band.iter().filter_map(|(p, s)| family(s).map(|f| (*p, f, traits(s, f), s.clone()))).collect();
    let mut all: Vec<(f32, &'static str)> = library()
        .iter()
        .filter_map(|&(n, f, t)| a.ears.judge(part, n, f, t).map(|t| (n, f, t)))
        .map(|(n, f, t)| (fit(n, f, t, part, a, real_genre, &band) + a.taste.sound(part, n, f, t) + if known.contains(&n) && (t.real || !real_genre) { head } else { 0.0 } + r.unit() * 2.0, n))
        .filter(|x| x.0 > f32::MIN / 2.0)
        .collect();
    all.sort_by(|x, y| y.0.total_cmp(&x.0));
    all.truncate(8);
    let best = all.first()?.0;
    all.retain(|x| x.0 > best - 2.5);
    Some(r.pick(&all).1)
}

/// Where a played instrument really sounds: (lowest, highest) MIDI note, and the longest note in
/// beats at 120 BPM a player would hold (breath, bow or decay). None = a synth: anywhere.
pub fn range(name: &str) -> Option<(u8, u8, f32)> {
    let n = name.to_lowercase();
    const REAL: &[(&str, (u8, u8, f32))] = &[
        ("upright bass", (28, 55, 4.0)),
        ("electric bass", (28, 60, 6.0)),
        ("flugelhorn", (52, 82, 6.0)),
        ("trumpets", (54, 82, 6.0)),
        ("horns mellow", (45, 77, 6.0)),
        ("clay flute", (60, 84, 5.0)),
        ("indian flute", (57, 88, 6.0)),
        ("vibraphone", (53, 89, 6.0)),
        ("marimba", (45, 96, 2.0)),
        ("xylophone", (65, 108, 1.0)),
        ("steel pan", (60, 89, 3.0)),
        ("celeste", (60, 108, 4.0)),
        ("music box", (72, 103, 3.0)),
        ("thumb piano", (55, 88, 2.0)),
        ("guitar", (40, 83, 6.0)),
        ("dobro", (43, 81, 6.0)),
        ("sitar", (48, 84, 5.0)),
        ("shamisen", (50, 84, 2.0)),
        ("koto", (45, 86, 3.0)),
        ("harpsichord", (29, 89, 3.0)),
        ("ac strings pizz", (36, 96, 1.0)),
        ("ac strings", (36, 96, 16.0)),
        ("harp concert", (24, 103, 6.0)),
    ];
    REAL.iter().find(|x| n.contains(x.0)).map(|x| x.1)
}

/// Write for the instrument: notes outside its range move by octaves into it, and none lasts
/// longer than a player could hold it.
pub fn suit(sound: &str, bpm: f32, notes: &mut [crate::producer::Note]) {
    let Some((lo, hi, secs2)) = range(sound) else { return };
    let longest = secs2 * bpm / 120.0;
    for n in notes.iter_mut() {
        while n.pitch < lo {
            n.pitch += 12;
        }
        while n.pitch > hi {
            n.pitch -= 12;
        }
        n.dur = n.dur.min(longest);
    }
}

/// Free instruments worth having, for when one is asked for by name: (words, the name Live's
/// browser shows, where it comes from).
const PLUGINS: &[(&str, &str, &str)] = &[
    ("surge", "Surge XT", "surge-synthesizer.github.io (free, GPL-3.0)"),
    ("dexed", "Dexed", "asb2m10.github.io/dexed (free, GPL-3.0)"),
    ("odin", "Odin2", "thewavewarden.com/odin2 (free, open source)"),
    ("six sines", "Six Sines", "github.com/baconpaul/six-sines (free, MIT)"),
    ("shortcircuit", "Shortcircuit XT", "github.com/surge-synthesizer/shortcircuit-xt (free, MIT, beta)"),
    ("sfizz", "sfizz", "sfz.tools/sfizz (free, BSD-2-Clause)"),
    ("cardinal", "Cardinal", "github.com/DISTRHO/Cardinal (free, GPL-3.0)"),
    ("vital", "Vital", "vital.audio (free basic version)"),
    ("decent sampler", "DecentSampler", "decentsamples.com (free)"),
    ("analog lab", "Analog Lab V", "arturia.com"),
];

/// A plugin named in the words: its name in Live's browser and where to get it.
pub fn plugin(words: &str) -> Option<(&'static str, &'static str)> {
    let w = words.to_lowercase();
    PLUGINS.iter().find(|p| w.contains(p.0)).map(|p| (p.1, p.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(style: Style) -> Ask<'static> {
        static NONE: std::sync::LazyLock<(crate::ears::Ears, crate::taste::Taste)> = std::sync::LazyLock::new(Default::default);
        Ask { style, dark: 0, energy: 0, wabi: false, stabs: false, genre: &[], bass: 0, used: &[], ears: &NONE.0, taste: &NONE.1 }
    }

    /// The traits of 200 picks.
    fn picks(part: &str, a: &Ask, band: &[(&str, String)]) -> Vec<(Traits, Family, &'static str)> {
        let mut r = Rand(7);
        (0..200).map(|_| choose(part, a, &[], band, &mut r).unwrap()).map(|n| (traits(n, family(n).unwrap()), family(n).unwrap(), n)).collect()
    }

    #[test]
    fn the_library_is_wide_and_safe_to_play_chords_on() {
        let n: usize = LIBRARY.iter().map(|x| x.1.len()).sum();
        assert!(n > 600, "{n}");
        assert!(LIBRARY.iter().flat_map(|x| x.1).all(|n| !plays_chords(n) && !n.starts_with("MPE")));
        assert!(plays_chords("Chord Key Stabs") && plays_chords("E-Piano CMaj7 Chord") && !plays_chords("Clavichord"));
    }

    #[test]
    fn the_choice_follows_the_music() {
        // held chords get sounds that hold, stabs ones that let go
        let held = picks("chords", &ask(Style::House), &[]);
        assert!(held.iter().filter(|x| x.0.hold >= 0).count() > 190);
        let stabs = picks("chords", &Ask { stabs: true, ..ask(Style::House) }, &[]);
        assert!(stabs.iter().filter(|x| x.0.hold <= 0).count() > 170);
        // dark music, dark sounds; worn ones for wabi-sabi
        let dark = |d: i8| picks("bass", &Ask { dark: d, ..ask(Style::House) }, &[]).iter().map(|x| x.0.light as i32).sum::<i32>();
        assert!(dark(2) < dark(-2));
        assert!(picks("chords", &Ask { wabi: true, ..ask(Style::Lofi) }, &[]).iter().filter(|x| x.0.worn).count() > 120);
        // a jazz band is played, not programmed
        let jazz = ["Dry Session Kit", "Upright Bass", "Grand Piano", "Ac Flugelhorn"];
        assert!(picks("bass", &Ask { genre: &jazz, ..ask(Style::Lofi) }, &[]).iter().all(|x| x.0.real));
        assert!(picks("lead", &Ask { genre: &jazz, ..ask(Style::Lofi) }, &[]).iter().filter(|x| x.0.real).count() > 180);
    }

    #[test]
    fn the_band_is_not_one_sound() {
        // over a pad, the melody mostly speaks (plucks, bells, keys) and is never another pad
        let band = [("chords", "Warm Analog Pad".to_string())];
        let over = picks("lead", &ask(Style::Pop), &band);
        assert!(over.iter().filter(|x| x.0.hold <= 0).count() > 150);
        assert!(over.iter().all(|x| x.1 != Family::Pad));
        // and it doesn't reach for what was just used
        let names: std::collections::BTreeSet<&str> = over.iter().map(|x| x.2).collect();
        assert!(names.len() > 25, "{}", names.len());
        let used: Vec<String> = names.iter().map(|x| x.to_string()).collect();
        let again = picks("lead", &Ask { used: &used, ..ask(Style::Pop) }, &band);
        assert!(again.iter().filter(|x| used.iter().any(|u| u == x.2)).count() < 60);
    }

    #[test]
    fn instruments_are_written_for() {
        let mut v = vec![crate::producer::Note { pitch: 96, start: 0.0, dur: 16.0, vel: 90 }, crate::producer::Note { pitch: 40, start: 0.0, dur: 1.0, vel: 90 }];
        suit("Ac Flugelhorn", 120.0, &mut v);
        assert!(v.iter().all(|n| (52..=82).contains(&n.pitch)) && v[0].pitch % 12 == 0 && v[0].dur == 6.0);
        let mut v = vec![crate::producer::Note { pitch: 100, start: 0.0, dur: 16.0, vel: 90 }];
        suit("Mega Saw", 120.0, &mut v);
        assert_eq!((v[0].pitch, v[0].dur), (100, 16.0));
        assert!(range("Synth Koto").is_some_and(|r| r.1 - r.0 >= 12));
        assert_eq!(plugin("use surge for the lead").unwrap().0, "Surge XT");
    }
}
