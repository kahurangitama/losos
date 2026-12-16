use mkapp::AppSpec;
use std::path::Path;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

#[test]
fn every_app_metadata_json_loads_and_icons_convert() {
    for app in ["calculator", "calendar", "counter", "keys", "files", "nes"] {
        let s = AppSpec::load(&root().join("apps").join(app).join("metadata.json")).unwrap_or_else(|e| panic!("{app}: {e}"));
        assert_eq!(s.id, format!("com.sc6531e.{app}"));
        assert!(s.icon.as_ref().is_none_or(|i| i.len() == sc_abi::ICON_BYTES));
    }
    // Apps without an icon entry show only their label in the launcher.
    assert!(AppSpec::load(&root().join("apps/counter/metadata.json")).unwrap().icon.is_none());
    assert!(AppSpec::load(&root().join("apps/calculator/metadata.json")).unwrap().icon.is_some());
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
        r#"{"id":"a","name":"A","icon":"missing.png"}"#,     // file not found
        r#"{"id":"a","name":"A","resources":[{"id":65535,"type":"binary","file":"x"}]}"#, // reserved icon id
        r#"{"id":"a","name":"A","resources":[{"id":1,"type":"video","file":"x"}]}"#,
        "not json",
    ] {
        assert!(AppSpec::from_json(bad, b).is_err(), "should reject: {bad}");
    }
}

#[test]
fn png_icon_conversion() {
    let png = std::fs::read(root().join("apps/calculator/icon.png")).unwrap();
    let icon = mkapp::png_to_icon(&png).unwrap();
    assert_eq!(icon.len(), 2048);
    let px: Vec<u16> = icon.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    assert!(px.iter().any(|&p| p == mkapp::img::ICON_KEY), "transparent corners become the colour key");
    assert!(px.iter().any(|&p| p != mkapp::img::ICON_KEY), "opaque pixels survive");
    assert!(mkapp::png_to_icon(b"not a png").is_err());
}

#[test]
fn sexy_files_get_short_sex_names_on_the_sd_image() {
    assert_eq!(&mkapp::fatimg::to_83("calc.sexy").unwrap(), b"CALC    SEX");
    assert_eq!(&mkapp::fatimg::to_83("calculator.sexy").unwrap(), b"CALCULATSEX");
    assert!(mkapp::fatimg::to_83("bad.name1").is_err());
}
