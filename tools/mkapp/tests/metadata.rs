use mkapp::AppSpec;
use std::path::Path;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

#[test]
fn every_app_metadata_json_loads_and_ships_all_icon_sizes() {
    let mut n = 0;
    for e in std::fs::read_dir(root().join("apps")).unwrap() {
        let dir = e.unwrap().path();
        let app = dir.file_name().unwrap().to_str().unwrap().to_string();
        if app == "paint" {
            continue; // a library
        }
        let s = AppSpec::load(&dir.join("metadata.json")).unwrap_or_else(|e| panic!("{app}: {e}"));
        assert_eq!(s.id, format!("com.sc6531e.{app}"));
        let icons = s.icons.unwrap_or_else(|| panic!("{app} ships no icons"));
        assert_eq!(icons.len(), sc_abi::ICON_SIDES.len());
        for (i, side) in icons.iter().zip(sc_abi::ICON_SIDES) {
            assert_eq!(i.len(), sc_abi::icon_bytes(side), "{app} {side}");
        }
        n += 1;
    }
    assert!(n >= 10);
}

#[test]
fn json_validation() {
    let b = Path::new(".");
    let ok = AppSpec::from_json(r#"{"id":"com.x.a","name":"A","schemes":["sms","tel"]}"#, b).unwrap();
    assert_eq!(ok.schemes, ["sms", "tel"]);
    for bad in [
        r#"{"name":"A"}"#,                                   // missing id
        r#"{"id":"com.x.a"}"#,                               // missing name
        r#"{"id":"Com.X","name":"A"}"#,                      // uppercase id
        r#"{"id":"a","name":"A","colour":"red"}"#,           // unknown key (typo protection)
        r#"{"id":"a","name":"A","schemes":["SMS"]}"#,        // scheme charset
        r#"{"id":"a","name":"A","icons":"missing"}"#,        // directory not found
        r#"{"id":"a","name":"A","icon":"icon.png"}"#,        // the old single icon is gone
        r#"{"id":"a","name":"A","resources":[{"id":65520,"type":"binary","file":"x"}]}"#, // reserved icon id
        r#"{"id":"a","name":"A","resources":[{"id":1,"type":"video","file":"x"}]}"#,
        "not json",
    ] {
        assert!(AppSpec::from_json(bad, b).is_err(), "should reject: {bad}");
    }
}

fn tiny_png(side: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut out = vec![];
    let mut enc = png::Encoder::new(&mut out, side, side);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().unwrap();
    w.write_image_data(&rgba.repeat((side * side) as usize)).unwrap();
    drop(w);
    out
}

#[test]
fn png_icon_conversion() {
    let icon = mkapp::png_to_icon(&tiny_png(24, [0xF8, 0x00, 0xF8, 255]), 24).unwrap();
    assert_eq!(icon.len(), 24 * 24 * 3);
    let (rgb, alpha) = icon.split_at(24 * 24 * 2);
    // 0xF81F is an ordinary colour
    assert!(rgb.chunks_exact(2).all(|c| u16::from_le_bytes([c[0], c[1]]) == 0xF81F));
    assert!(alpha.iter().all(|&a| a == 255));
    assert!(mkapp::png_to_icon(b"not a png", 24).is_err());
}

#[test]
fn icons_keep_their_alpha_and_must_be_exact() {
    assert!(mkapp::png_to_icon(&tiny_png(32, [1, 2, 3, 255]), 24).is_err(), "wrong size is never resized");
    let half = mkapp::png_to_icon(&tiny_png(24, [200, 100, 50, 128]), 24).unwrap();
    assert!(half[24 * 24 * 2..].iter().all(|&a| a == 128), "alpha is stored, not rejected");
    assert!(mkapp::png_to_icon(&tiny_png(24, [9, 9, 9, 0]), 24).is_err(), "an empty icon is an error");
}

#[test]
fn sexy_files_get_short_sex_names_on_the_sd_image() {
    assert_eq!(&mkapp::fatimg::to_83("calc.sexy").unwrap(), b"CALC    SEX");
    assert_eq!(&mkapp::fatimg::to_83("calculator.sexy").unwrap(), b"CALCULATSEX");
    assert!(mkapp::fatimg::to_83("bad.name1").is_err());
}

#[test]
fn permissions_are_named_and_checked() {
    let b = Path::new(".");
    let s = AppSpec::from_json(r#"{"id":"com.x.a","name":"A","permissions":["display.direct"]}"#, b).unwrap();
    assert_eq!(s.permissions, sc_abi::perm::DISPLAY_DIRECT);
    assert_eq!(AppSpec::from_json(r#"{"id":"com.x.a","name":"A"}"#, b).unwrap().permissions, 0);
    let e = AppSpec::from_json(r#"{"id":"com.x.a","name":"A","permissions":["root"]}"#, b).unwrap_err();
    assert!(e.to_string().contains("display.direct"), "{e}");
}
