//! GM1 program/percussion mapping and percussion profiles.
pub const PROGRAM_NAMES: [&str; 128] = [
    "Acoustic Grand Piano",
    "Bright Acoustic Piano",
    "Electric Grand Piano",
    "Honky-tonk Piano",
    "Electric Piano 1",
    "Electric Piano 2",
    "Harpsichord",
    "Clavinet",
    "Celesta",
    "Glockenspiel",
    "Music Box",
    "Vibraphone",
    "Marimba",
    "Xylophone",
    "Tubular Bells",
    "Dulcimer",
    "Drawbar Organ",
    "Percussive Organ",
    "Rock Organ",
    "Church Organ",
    "Reed Organ",
    "Accordion",
    "Harmonica",
    "Tango Accordion",
    "Acoustic Guitar (nylon)",
    "Acoustic Guitar (steel)",
    "Electric Guitar (jazz)",
    "Electric Guitar (clean)",
    "Electric Guitar (muted)",
    "Overdriven Guitar",
    "Distortion Guitar",
    "Guitar Harmonics",
    "Acoustic Bass",
    "Electric Bass (finger)",
    "Electric Bass (pick)",
    "Fretless Bass",
    "Slap Bass 1",
    "Slap Bass 2",
    "Synth Bass 1",
    "Synth Bass 2",
    "Violin",
    "Viola",
    "Cello",
    "Contrabass",
    "Tremolo Strings",
    "Pizzicato Strings",
    "Orchestral Harp",
    "Timpani",
    "String Ensemble 1",
    "String Ensemble 2",
    "Synth Strings 1",
    "Synth Strings 2",
    "Choir Aahs",
    "Voice Oohs",
    "Synth Voice",
    "Orchestra Hit",
    "Trumpet",
    "Trombone",
    "Tuba",
    "Muted Trumpet",
    "French Horn",
    "Brass Section",
    "Synth Brass 1",
    "Synth Brass 2",
    "Soprano Sax",
    "Alto Sax",
    "Tenor Sax",
    "Baritone Sax",
    "Oboe",
    "English Horn",
    "Bassoon",
    "Clarinet",
    "Piccolo",
    "Flute",
    "Recorder",
    "Pan Flute",
    "Blown Bottle",
    "Shakuhachi",
    "Whistle",
    "Ocarina",
    "Lead 1 (square)",
    "Lead 2 (sawtooth)",
    "Lead 3 (calliope)",
    "Lead 4 (chiff)",
    "Lead 5 (charang)",
    "Lead 6 (voice)",
    "Lead 7 (fifths)",
    "Lead 8 (bass + lead)",
    "Pad 1 (new age)",
    "Pad 2 (warm)",
    "Pad 3 (polysynth)",
    "Pad 4 (choir)",
    "Pad 5 (bowed)",
    "Pad 6 (metallic)",
    "Pad 7 (halo)",
    "Pad 8 (sweep)",
    "FX 1 (rain)",
    "FX 2 (soundtrack)",
    "FX 3 (crystal)",
    "FX 4 (atmosphere)",
    "FX 5 (brightness)",
    "FX 6 (goblins)",
    "FX 7 (echoes)",
    "FX 8 (sci-fi)",
    "Sitar",
    "Banjo",
    "Shamisen",
    "Koto",
    "Kalimba",
    "Bag Pipe",
    "Fiddle",
    "Shanai",
    "Tinkle Bell",
    "Agogo",
    "Steel Drums",
    "Woodblock",
    "Taiko Drum",
    "Melodic Tom",
    "Synth Drum",
    "Reverse Cymbal",
    "Guitar Fret Noise",
    "Breath Noise",
    "Seashore",
    "Bird Tweet",
    "Telephone Ring",
    "Helicopter",
    "Applause",
    "Gunshot",
];
pub const DRUM_NAMES: [&str; 47] = [
    "Acoustic Bass Drum",
    "Bass Drum 1",
    "Side Stick",
    "Acoustic Snare",
    "Hand Clap",
    "Electric Snare",
    "Low Floor Tom",
    "Closed Hi-Hat",
    "High Floor Tom",
    "Pedal Hi-Hat",
    "Low Tom",
    "Open Hi-Hat",
    "Low-Mid Tom",
    "Hi-Mid Tom",
    "Crash Cymbal 1",
    "High Tom",
    "Ride Cymbal 1",
    "Chinese Cymbal",
    "Ride Bell",
    "Tambourine",
    "Splash Cymbal",
    "Cowbell",
    "Crash Cymbal 2",
    "Vibraslap",
    "Ride Cymbal 2",
    "Hi Bongo",
    "Low Bongo",
    "Mute Hi Conga",
    "Open Hi Conga",
    "Low Conga",
    "High Timbale",
    "Low Timbale",
    "High Agogo",
    "Low Agogo",
    "Cabasa",
    "Maracas",
    "Short Whistle",
    "Long Whistle",
    "Short Guiro",
    "Long Guiro",
    "Claves",
    "Hi Wood Block",
    "Low Wood Block",
    "Mute Cuica",
    "Open Cuica",
    "Mute Triangle",
    "Open Triangle",
];
pub fn program_name(p: u8) -> Option<&'static str> {
    PROGRAM_NAMES.get(p as usize).copied()
}
pub fn drum_name(key: u8) -> Option<&'static str> {
    key.checked_sub(35)
        .and_then(|k| DRUM_NAMES.get(k as usize))
        .copied()
}
#[derive(Clone, Copy)]
#[allow(dead_code)] // the compact sound of the original uses the rest
pub(crate) struct Drum {
    pub pitch: u8,
    pub noise: u8,
    pub decay: u16,
    pub harmonic: u8,
    pub filter: u8,
    pub choke: u8,
}
const fn drum(pitch: u8, noise: u8, decay: u16, harmonic: u8, filter: u8, choke: u8) -> Drum {
    Drum {
        pitch,
        noise,
        decay,
        harmonic,
        filter,
        choke,
    }
}
pub(crate) const DRUMS: [Drum; 47] = [
    drum(35, 20, 180, 8, 5, 0),    // 35 Acoustic Bass Drum
    drum(36, 12, 145, 8, 5, 0),    // 36 Bass Drum 1
    drum(68, 70, 42, 65, 2, 0),    // 37 Side Stick
    drum(53, 95, 125, 28, 2, 0),   // 38 Acoustic Snare
    drum(75, 119, 95, 8, 2, 0),    // 39 Hand Clap
    drum(57, 105, 105, 38, 1, 0),  // 40 Electric Snare
    drum(40, 28, 220, 28, 4, 0),   // 41 Low Floor Tom
    drum(92, 125, 42, 20, 1, 1),   // 42 Closed Hi-Hat
    drum(43, 25, 200, 30, 4, 0),   // 43 High Floor Tom
    drum(88, 118, 65, 15, 1, 1),   // 44 Pedal Hi-Hat
    drum(45, 28, 190, 28, 4, 0),   // 45 Low Tom
    drum(94, 123, 340, 28, 1, 1),  // 46 Open Hi-Hat
    drum(48, 25, 175, 30, 4, 0),   // 47 Low-Mid Tom
    drum(50, 22, 160, 36, 4, 0),   // 48 Hi-Mid Tom
    drum(98, 112, 900, 55, 1, 0),  // 49 Crash Cymbal 1
    drum(53, 22, 145, 35, 4, 0),   // 50 High Tom
    drum(96, 97, 750, 68, 1, 0),   // 51 Ride Cymbal 1
    drum(93, 117, 620, 75, 2, 0),  // 52 Chinese Cymbal
    drum(91, 48, 410, 100, 1, 0),  // 53 Ride Bell
    drum(88, 110, 180, 60, 1, 0),  // 54 Tambourine
    drum(100, 115, 315, 45, 1, 0), // 55 Splash Cymbal
    drum(80, 12, 190, 85, 2, 0),   // 56 Cowbell
    drum(99, 116, 1000, 70, 1, 0), // 57 Crash Cymbal 2
    drum(69, 100, 230, 40, 3, 0),  // 58 Vibraslap
    drum(95, 101, 820, 80, 1, 0),  // 59 Ride Cymbal 2
    drum(66, 20, 105, 37, 3, 0),   // 60 Hi Bongo
    drum(60, 19, 130, 34, 3, 0),   // 61 Low Bongo
    drum(62, 31, 70, 25, 3, 0),    // 62 Mute Hi Conga
    drum(60, 25, 175, 30, 3, 0),   // 63 Open Hi Conga
    drum(55, 26, 205, 24, 3, 0),   // 64 Low Conga
    drum(65, 44, 165, 49, 3, 0),   // 65 High Timbale
    drum(61, 41, 180, 46, 3, 0),   // 66 Low Timbale
    drum(85, 12, 220, 65, 2, 0),   // 67 High Agogo
    drum(78, 13, 240, 62, 2, 0),   // 68 Low Agogo
    drum(91, 123, 99, 18, 2, 0),   // 69 Cabasa
    drum(94, 126, 83, 12, 2, 0),   // 70 Maracas
    drum(90, 3, 120, 14, 1, 0),    // 71 Short Whistle
    drum(90, 3, 400, 16, 1, 0),    // 72 Long Whistle
    drum(78, 113, 125, 37, 3, 0),  // 73 Short Guiro
    drum(79, 112, 350, 35, 3, 0),  // 74 Long Guiro
    drum(86, 13, 52, 76, 2, 0),    // 75 Claves
    drum(83, 28, 68, 52, 3, 0),    // 76 Hi Wood Block
    drum(76, 25, 90, 45, 3, 0),    // 77 Low Wood Block
    drum(62, 26, 100, 42, 3, 0),   // 78 Mute Cuica
    drum(67, 22, 190, 47, 3, 0),   // 79 Open Cuica
    drum(96, 18, 90, 90, 1, 2),    // 80 Mute Triangle
    drum(96, 13, 620, 100, 1, 2),  // 81 Open Triangle
];
