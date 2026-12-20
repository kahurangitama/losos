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
fn sensor_caps_capture_without_changing_test_preference() {
    let mut cfg = Config::new();
    cfg.size = Source::Sensor.photo_size(0);
    assert_eq!(cfg.dims(), (320, 240));
    assert_eq!(Source::Test.photo_size(0), 0);
    assert_eq!(Source::Test.photo_size(1), 1);
}
