use super::*;

#[test]
fn config_roundtrip_and_clamp() {
    let c = Config { flash: 3, timer: 2, ev: -3, zoom: 25, grid: true, size: 1, quality: 2, stamp: true };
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
    assert_eq!(parse_name(b"IMG_0327.JPG"), Some(327));
    assert_eq!(parse_name(b"img_0001.jpg"), Some(1));
    assert_eq!(parse_name(b"IMG_03x7.JPG"), None);
    assert_eq!(parse_name(b"IMG_0327.PNG"), None);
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
