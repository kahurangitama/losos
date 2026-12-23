use super::*;

#[test]
fn config_roundtrip_and_clamp() {
    let c = Config { flash: 3, timer: 2, ev: -3, zoom: 25, grid: true, size: 1, quality: 2, stamp: true, format: 0 };
    // written before films came
    assert_eq!(Config::decode(&c.encode()[..9]), c);
    assert_eq!(Config::decode(&[&c.encode()[..9], &[77]].concat()).format, 0);
    assert_eq!(Config::decode(&c.encode()), c);
    assert_eq!(Config::decode(&[]), Config::new());
    let mut b = c.encode();
    b[1] = 200;
    b[3] = 100;
    b[4] = 2;
    let d = Config::decode(&b);
    assert_eq!((d.flash, d.ev, d.zoom), (3, 4, 10));
}

#[test]
fn names() {
    assert_eq!(parse_name(b"IMG_0327.JPG", b"IMG_", b"JPG"), Some(327));
    assert_eq!(parse_name(b"img_0001.jpg", b"IMG_", b"JPG"), Some(1));
    assert_eq!(parse_name(b"IMG_03x7.JPG", b"IMG_", b"JPG"), None);
    assert_eq!(parse_name(b"IMG_0327.PNG", b"IMG_", b"JPG"), None);
    assert_eq!(parse_name(b"VID_0012.AVI", b"VID_", b"AVI"), Some(12));
    assert_eq!(parse_name(b"VID_0012.AVI", b"IMG_", b"JPG"), None);
    assert_eq!(next_number(327), 328);
    assert_eq!(next_number(9999), 9999);
    let mut b = [0u8; 24];
    assert_eq!(path_for(42, &mut b), "/DCIM/IMG_0042.JPG");
}

#[test]
fn zoom_matches_a_copy_made_beforehand() {
    let (w, h) = (48usize, 36usize);
    let orig: Vec<u16> = (0..w * h).map(|i| (i * 7 + 3) as u16).collect();
    for zoom in [11u32, 15, 20, 40] {
        let mut a = orig.clone();
        zoom_in_place(&mut a, w, h, zoom);
        let (cx, cy) = (w as i32 / 2, h as i32 / 2);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let (sx, sy) = (cx + (x - cx) * 10 / zoom as i32, cy + (y - cy) * 10 / zoom as i32);
                assert_eq!(a[y as usize * w + x as usize], orig[sy as usize * w + sx as usize], "zoom {zoom} at {x},{y}");
            }
        }
    }
    let mut a = orig.clone();
    zoom_in_place(&mut a, w, h, 10);
    assert_eq!(a, orig);
}

#[test]
fn exposure_brightens_and_darkens() {
    let mut p = [rgb565(0x606060)];
    apply_ev(&mut p, 2);
    assert!(p[0] > rgb565(0x606060));
    let mut q = [rgb565(0x606060)];
    apply_ev(&mut q, -2);
    assert!(q[0] < rgb565(0x606060));
    let mut w = [0xffffu16];
    apply_ev(&mut w, 4);
    assert_eq!(w[0], 0xffff);
}

#[test]
fn scene_has_sky_lake_and_moves() {
    let (w, h) = (160, 120);
    let mut a = vec![0u16; w * h];
    let mut b = vec![0u16; w * h];
    scene::render(&mut a, w, h, 0);
    scene::render(&mut b, w, h, 5000);
    assert_ne!(a[0], a[(h - 1) * w]);
    assert_ne!(a, b);
    assert!(a.iter().any(|&p| p == rgb565(0xf0f4ff) || p != 0));
}

#[test]
fn a_test_photo_encodes_to_a_jpeg_that_decodes() {
    let (w, h) = (320, 240);
    let mut px = vec![0u16; w * h];
    scene::render(&mut px, w, h, 1234);
    let mut out = vec![0u8; JPEG_MAX];
    let n = encode_rgb565(&px, w, h, 70, &mut out).expect("fits");
    assert!(n > 1000 && n < JPEG_MAX);
    assert_eq!(&out[..2], &[0xff, 0xd8]);
    if let Ok(dir) = std::env::var("JPEG_OUT") {
        std::fs::write(format!("{dir}/camera_test.jpg"), &out[..n]).unwrap();
    }
}

#[test]
fn sensor_pictures_are_the_viewfinder_frame_test_pictures_follow_the_setting() {
    let mut cfg = Config::new();
    assert_eq!(Source::Sensor.photo_dims(&cfg), (240, 320));
    assert_eq!(Source::Test.photo_dims(&cfg), (640, 480));
    cfg.size = 1;
    assert_eq!(Source::Sensor.photo_dims(&cfg), (240, 320));
    assert_eq!(Source::Test.photo_dims(&cfg), (320, 240));
}

#[test]
fn fit_keeps_the_aspect() {
    assert_eq!(fit(240, 320, 240, 180), (134, 180));
    assert_eq!(fit(640, 480, 240, 180), (240, 180));
    assert_eq!(fit(240, 320, 240, 320), (240, 320));
    assert_eq!(fit(320, 240, 240, 320), (240, 180));
    assert_eq!(fit(1, 1000, 240, 180), (2, 180));
}

#[test]
fn thumbnail_takes_the_middle_of_a_portrait_picture() {
    // 4 x 8 portrait: rows 0..2 = 1, rows 2..5 = 2 (the 4:3 middle is rows 2..5), rows 5..8 = 3
    let mut src = [0u16; 32];
    for (i, p) in src.iter_mut().enumerate() {
        *p = match i / 4 { 0 | 1 => 1, 2..=4 => 2, _ => 3 };
    }
    let mut dst = [0u16; 4];
    shrink_4_3(&src, 4, 8, &mut dst, 2, 2);
    assert_eq!(dst, [2; 4]);
}

// the reader of the film player
#[allow(dead_code)]
#[path = "../../video/src/avi.rs"]
mod avi;

#[derive(Default)]
struct Disk(Vec<u8>, usize);

impl film::File for Disk {
    fn append(&mut self, data: &[u8]) -> bool {
        // full after `.1` bytes
        let ok = self.0.len() + data.len() <= self.1;
        if ok {
            self.0.extend(data);
        }
        ok
    }
    fn patch(&mut self, at: u32, data: &[u8]) -> bool {
        self.0[at as usize..][..data.len()].copy_from_slice(data);
        true
    }
}

fn reader(f: &[u8]) -> impl FnMut(u32, &mut [u8]) -> usize + '_ {
    move |at, b| {
        let from = &f[f.len().min(at as usize)..];
        let n = from.len().min(b.len());
        b[..n].copy_from_slice(&from[..n]);
        n
    }
}

/// `ms` of film: a picture whenever `camera` has one, holding its moment; sound in lumps of 512, counting. Returns the file and whether all went well.
fn take(ms: u32, sound: bool, room: usize, finish: bool, camera: impl Fn(u32) -> bool) -> (Vec<u8>, bool) {
    let (mut buf, mut parts, mut pcm) = (vec![0; film::BUFFER], vec![0; 40_000], vec![0; film::PIECE]);
    let mut f = Film::new(&mut buf, &mut parts, &mut pcm, sound);
    let mut head = [0; film::HEAD];
    f.head(0, &mut head);
    let mut d = Disk(head.to_vec(), room);
    let mut ok = true;
    for t in 0..ms {
        if sound && t % 32 == 31 {
            let from = f.samples.unwrap();
            let new: Vec<i16> = (from..from + 512).map(|s| s as i16).collect();
            ok &= f.sound(&new, &mut d);
        }
        if camera(t) {
            let moment = f.moment().unwrap_or(t * film::FPS / 1000);
            let mut jpeg = vec![9; 9000 + (t as usize * 37) % 5001];
            jpeg[..4].copy_from_slice(&t.to_le_bytes());
            ok &= f.picture(&jpeg, moment, &mut d);
        }
        if !ok {
            return (d.0, false);
        }
    }
    if finish {
        let moment = f.moment().unwrap_or(f.frames);
        ok = f.finish(moment, &mut d);
    }
    (d.0, ok)
}

fn open(f: &[u8]) -> Box<avi::Film> {
    let mut v = Box::new(avi::Film::EMPTY);
    assert!(v.open(&mut reader(f), &mut [0; 4096]));
    assert_eq!((v.head.w, v.head.h, v.head.sound.is_some()), (240, 320, v.head.sound.is_some()));
    v
}

/// Moments the film shows its pictures at, and those they were taken at.
fn shown(f: &[u8]) -> Vec<(u32, Option<u32>)> {
    let mut v = open(f);
    let mut out = vec![];
    while let Some((at, n)) = v.next(&mut reader(f)) {
        let taken = (n != 0).then(|| u32::from_le_bytes(f[at as usize..][..4].try_into().unwrap()));
        out.push((v.head.ms(out.len() as u32), taken));
    }
    out
}

#[test]
fn a_film_keeps_pictures_and_sound_together() {
    // as fast as the film, slower, faster, and with a gap
    let cameras: [(&str, fn(u32) -> bool); 4] = [("15", |t| t * 3 % 200 < 3), ("7.5", |t| t % 133 == 0), ("20", |t| t % 50 == 0), ("gap", |t| t * 3 % 200 < 3 && !(3000..4100).contains(&t))];
    for (name, camera) in cameras {
        for sound in [true, false] {
            let (f, ok) = take(10_000, sound, usize::MAX, true, camera);
            assert!(ok);
            assert_eq!(f.len(), 8 + u32::from_le_bytes(f[4..8].try_into().unwrap()) as usize);
            let s = shown(&f);
            let v = open(&f);
            assert_eq!(v.head.count as usize, s.len(), "the index has every picture");
            assert!((148..=152).contains(&s.len()), "{name} {}", s.len());
            for (at, taken) in &s {
                if let Some(taken) = taken {
                    assert!(at.abs_diff(*taken) <= 140, "{name} {sound}: taken {taken}, shown {at}");
                }
            }
            let real = s.iter().filter(|s| s.1.is_some()).count();
            assert!(real >= match name { "7.5" => 74, "gap" => 130, _ => 145 }, "{name} {sound} {real}");
            if sound {
                let mut v = v;
                assert!(v.seek_sound(0, &mut reader(&f)));
                let (mut n, mut b) = (0u32, [0; 1000]);
                loop {
                    let got = v.sound(&mut reader(&f), &mut b);
                    if got == 0 {
                        break;
                    }
                    for x in b[..got].chunks(2) {
                        assert_eq!(i16::from_le_bytes([x[0], x[1]]), n as i16);
                        n += 1;
                    }
                }
                assert_eq!(n, 312 * 512);
                // sound that lies past the first piece is found through the index
                assert!(v.seek_sound(7000, &mut reader(&f)));
                assert_eq!(v.sound(&mut reader(&f), &mut b[..2]), 2);
                assert_eq!(i16::from_le_bytes([b[0], b[1]]), (7 * 16_000) as i16);
            }
        }
    }
}

#[test]
fn a_film_that_was_cut_off_plays_up_to_there() {
    let camera = |t| t * 3 % 200 < 3;
    for (f, all) in [take(5000, true, usize::MAX, false, camera), take(20_000, true, 700_000, true, camera)] {
        assert_eq!((f.len() - film::HEAD) % (32 * 1024), 0, "whole blocks");
        assert_eq!(open(&f).head.count, 0);
        assert!(shown(&f).len() > 40, "{all}");
    }
    // the last blocks, or the index, did not fit
    let whole = take(5000, true, usize::MAX, true, camera).0.len();
    let (f, ok) = take(5000, true, whole - 1, true, camera);
    assert!(!ok && shown(&f).len() > 60);
}

#[test]
fn a_film_stops_when_its_lists_are_full() {
    let (mut buf, mut parts, mut pcm) = (vec![0; film::BUFFER], vec![0; 100], vec![0; film::PIECE]);
    let mut f = Film::new(&mut buf, &mut parts, &mut pcm, true);
    let mut d = Disk(vec![0; film::HEAD], usize::MAX);
    for _ in 0..200 {
        assert!(f.sound(&[5; 1066], &mut d));
        assert!(f.picture(&[1; 3], f.moment().unwrap(), &mut d));
    }
    assert!(f.full());
    let moment = f.moment().unwrap();
    assert!(f.finish(moment, &mut d));
    assert!(shown(&d.0).len() > 65);
}
