//! The circuits and the look of their places: shape, hills, colours, sky and what stands beside the road.
use crate::track::{Hill, TrackDef};
use sc_3d::Palette;

/// Things that stand beside the road.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Prop {
    Pine,
    Tree,
    Bush,
    Rock,
    Cactus,
    Snowman,
}

pub struct Theme {
    pub ground: Palette,
    /// Two road greys, kerb colour, line colour.
    pub road: Palette,
    pub sky_top: [u8; 3],
    pub sky_horizon: [u8; 3],
    /// Far and near ridge colours, snow or sunlit caps, and how high the ridges rise (pixels at 240x320).
    pub ridge: [[u8; 3]; 2],
    pub cap: [u8; 3],
    pub ridge_h: [u8; 2],
    pub clouds: u8,
    pub fog: [i32; 2],
    pub ambient: i32,
    /// Scenery scattered beside the road with its share (out of the total).
    pub scatter: &'static [(Prop, u8)],
    pub scatter_n: usize,
    /// Street lamps along the road every this many samples (0 = none).
    pub lamps: usize,
    /// Buildings in rows along the road (city).
    pub towers: bool,
}

pub struct TrackInfo {
    pub def: TrackDef,
    pub theme: Theme,
    /// Name on screen.
    pub title: &'static str,
    /// Time trial medals: gold, silver and bronze lap times in percent of the track's ideal lap.
    pub par: [i32; 3],
}

const fn hill(amp: f32, wx: f32, wz: f32, phase: i32) -> Hill {
    Hill { amp, wx, wz, phase }
}

const NONE: Hill = hill(0.0, 1.0, 1.0, 0);

pub const TRACKS: [TrackInfo; 4] = [
    TrackInfo {
        title: "GREEN VALLEY",
        def: TrackDef {
            name: "valley",
            ctrl: &[[0, -80], [50, -80], [90, -50], [95, 0], [65, 35], [70, 75], [30, 95], [-20, 80], [-30, 40], [-70, 30], [-95, -10], [-80, -55], [-45, -75]],
            hills: [hill(3.0, 150.0, 190.0, 300), hill(1.6, 70.0, 95.0, 1100), NONE],
            walls: 40,
        },
        theme: Theme {
            ground: [[74, 150, 64], [62, 136, 58], [96, 160, 70], [118, 112, 72]],
            road: [[88, 88, 94], [100, 100, 106], [212, 40, 40], [240, 240, 240]],
            sky_top: [60, 116, 210],
            sky_horizon: [196, 220, 242],
            ridge: [[128, 162, 196], [86, 132, 104]],
            cap: [236, 240, 248],
            ridge_h: [46, 26],
            clouds: 9,
            fog: [30, 88],
            ambient: 80,
            scatter: &[(Prop::Tree, 5), (Prop::Pine, 3), (Prop::Bush, 3), (Prop::Rock, 1)],
            scatter_n: 70,
            lamps: 0,
            towers: false,
        },
        par: [104, 112, 124],
    },
    TrackInfo {
        title: "RED CANYON",
        def: TrackDef {
            name: "canyon",
            ctrl: &[
                [0, -110],
                [60, -105],
                [105, -72],
                [115, -12],
                [88, 38],
                [100, 88],
                [60, 125],
                [2, 118],
                [-30, 82],
                [-76, 96],
                [-116, 62],
                [-122, 0],
                [-96, -56],
                [-55, -102],
            ],
            hills: [hill(2.2, 100.0, 120.0, 700), hill(1.6, 150.0, 120.0, 200), NONE],
            walls: 150,
        },
        theme: Theme {
            ground: [[212, 150, 92], [200, 136, 82], [178, 104, 66], [226, 176, 116]],
            road: [[96, 86, 82], [108, 98, 92], [230, 230, 230], [240, 200, 60]],
            sky_top: [70, 120, 200],
            sky_horizon: [242, 214, 176],
            ridge: [[196, 128, 104], [164, 86, 62]],
            cap: [226, 160, 120],
            ridge_h: [34, 52],
            clouds: 3,
            fog: [34, 92],
            ambient: 90,
            scatter: &[(Prop::Cactus, 4), (Prop::Rock, 6), (Prop::Bush, 1)],
            scatter_n: 60,
            lamps: 0,
            towers: false,
        },
        par: [104, 112, 124],
    },
    TrackInfo {
        title: "NEON CITY",
        def: TrackDef {
            name: "city",
            ctrl: &[
                [-80, -92],
                [-20, -96],
                [40, -94],
                [90, -84],
                [106, -40],
                [96, 10],
                [104, 60],
                [76, 98],
                [22, 94],
                [4, 62],
                [-22, 30],
                [-60, 28],
                [-92, 50],
                [-118, 34],
                [-124, -14],
                [-108, -60],
            ],
            hills: [hill(0.6, 120.0, 150.0, 0), NONE, NONE],
            walls: 0,
        },
        theme: Theme {
            ground: [[92, 94, 100], [84, 86, 92], [70, 110, 72], [110, 110, 116]],
            road: [[60, 62, 70], [70, 72, 80], [240, 200, 40], [235, 235, 235]],
            sky_top: [40, 70, 150],
            sky_horizon: [170, 186, 214],
            ridge: [[120, 130, 160], [96, 104, 130]],
            cap: [150, 160, 190],
            ridge_h: [30, 0],
            clouds: 5,
            fog: [30, 86],
            ambient: 84,
            scatter: &[(Prop::Tree, 2), (Prop::Bush, 2)],
            scatter_n: 24,
            lamps: 6,
            towers: true,
        },
        par: [104, 112, 124],
    },
    TrackInfo {
        title: "ALPINE PASS",
        def: TrackDef {
            name: "alpine",
            ctrl: &[
                [0, -122],
                [52, -116],
                [92, -88],
                [104, -42],
                [80, 0],
                [100, 40],
                [124, 82],
                [90, 120],
                [40, 114],
                [18, 72],
                [-26, 52],
                [-52, 98],
                [-96, 114],
                [-128, 70],
                [-116, 12],
                [-74, -18],
                [-96, -70],
                [-56, -112],
            ],
            hills: [hill(5.0, 210.0, 240.0, 500), hill(2.0, 90.0, 120.0, 1700), hill(0.8, 40.0, 50.0, 300)],
            walls: 110,
        },
        theme: Theme {
            ground: [[236, 240, 246], [222, 228, 238], [140, 140, 150], [206, 214, 228]],
            road: [[80, 82, 90], [92, 94, 102], [40, 90, 210], [240, 240, 240]],
            sky_top: [90, 130, 200],
            sky_horizon: [214, 224, 238],
            ridge: [[150, 164, 190], [110, 120, 140]],
            cap: [246, 248, 252],
            ridge_h: [70, 44],
            clouds: 7,
            fog: [26, 84],
            ambient: 92,
            scatter: &[(Prop::Pine, 9), (Prop::Rock, 2), (Prop::Snowman, 1)],
            scatter_n: 80,
            lamps: 0,
            towers: false,
        },
        par: [108, 117, 130],
    },
];
