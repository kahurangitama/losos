use losos_wallpaper::*;
#[test]
fn scanline_and_pixel_agree() {
    for style in Style::ALL {
        let r = Renderer::new(Config::new(style, 42), 37, 23).unwrap();
        let mut row = [Rgb666::default(); 40];
        for y in 0..23 {
            row[37] = Rgb666 {
                r: 99,
                g: 99,
                b: 99,
            };
            r.scanline666(y, &mut row).unwrap();
            for x in 0..37 {
                assert_eq!(row[x], r.pixel666(x, y).unwrap());
                assert!(row[x].r < 64 && row[x].g < 64 && row[x].b < 64);
                assert!(row[x].packed() <= 0x3ffff);
            }
            assert_eq!(row[37].r, 99);
        }
    }
}
#[test]
fn dirty_span_agrees_with_full_line() {
    for style in Style::ALL {
        let r = Renderer::new(Config::new(style, 113), 320, 240).unwrap();
        let mut full = [Rgb666::default(); 320];
        let mut span = [Rgb666::default(); 47];
        r.scanline666(71, &mut full).unwrap();
        r.span666(71, 33, &mut span).unwrap();
        assert_eq!(&full[33..80], &span);
        let mut a = [0u16; 320];
        let mut b = [0u16; 47];
        r.scanline565(71, &mut a).unwrap();
        r.span565(71, 33, &mut b).unwrap();
        assert_eq!(&a[33..80], &b);
    }
}
#[test]
fn seeds_and_phases_change_image() {
    for style in Style::ALL {
        let mut a = Renderer::new(Config::new(style, 42), 47, 35).unwrap();
        let b = Renderer::new(Config::new(style, 42), 47, 35).unwrap();
        let c = Renderer::new(Config::new(style, 113), 47, 35).unwrap();
        let mut aa = [Rgb666::default(); 47];
        let mut bb = aa;
        let mut cc = aa;
        a.scanline666(17, &mut aa).unwrap();
        b.scanline666(17, &mut bb).unwrap();
        assert_eq!(aa, bb);
        c.scanline666(17, &mut cc).unwrap();
        assert_ne!(aa, cc);
        a.set_phase(13000);
        a.scanline666(17, &mut aa).unwrap();
        assert_ne!(aa, bb);
    }
}
#[test]
fn edge_dimensions_and_bounds() {
    let cfg = Config::new(Style::Orbs, u32::MAX);
    assert!(matches!(
        Renderer::new(cfg, 0, 5),
        Err(RenderError::InvalidDimensions)
    ));
    assert!(matches!(
        Renderer::new(cfg, 4097, 5),
        Err(RenderError::InvalidDimensions)
    ));
    for w in [1, 2, 320, 4096] {
        for h in [1, 2, 240, 4096] {
            for style in Style::ALL {
                let mut cfg = Config::new(style, u32::MAX);
                cfg.phase = u16::MAX;
                let r = Renderer::new(cfg, w, h).unwrap();
                for x in [0, w / 2, w - 1] {
                    for y in [0, h / 2, h - 1] {
                        r.pixel666(x, y).unwrap();
                    }
                }
                assert_eq!(r.pixel666(w, 0), Err(RenderError::OutOfBounds));
                assert_eq!(
                    r.span666(0, w, &mut [Rgb666::default(); 1]),
                    Err(RenderError::OutOfBounds)
                );
                assert!(r.span666(0, w, &mut []).is_ok());
            }
        }
    }
}
#[test]
fn packing_is_correct() {
    let p = Rgb666 { r: 63, g: 32, b: 1 };
    assert_eq!(p.packed(), (63 << 12) | (32 << 6) | 1);
    assert_eq!(p.msb_bytes(), [252, 128, 4]);
    assert_eq!(
        Rgb666 {
            r: 63,
            g: 63,
            b: 63
        }
        .rgb888(),
        [255, 255, 255]
    );
}
#[test]
fn white_and_black_palette_endpoints() {
    for v in [0, 255] {
        let s = Style::Aurora;
        let mut cfg = Config::new(s, 42);
        cfg.palette = Palette::new([v; 3], [v; 3], [v; 3], [v; 3], [v; 3]);
        let r = Renderer::new(cfg, 16, 16).unwrap();
        for y in 0..16 {
            for x in 0..16 {
                let p = r.pixel666(x, y).unwrap();
                assert_eq!(p.r, if v == 0 { 0 } else { 63 });
                assert_eq!(p.r, p.b);
                assert_eq!(p.r, p.g);
            }
        }
    }
}
#[test]
fn varied_seeds_and_aspects_render_without_overflow() {
    for style in Style::ALL {
        for seed in [0, 1, 42, 113, u32::MAX] {
            for (w, h) in [(32, 24), (24, 32), (64, 64), (128, 8), (8, 128)] {
                let mut cfg = Config::new(style, seed);
                cfg.phase = (seed as u16).wrapping_mul(313);
                let r = Renderer::new(cfg, w, h).unwrap();
                let mut out = vec![Rgb666::default(); w];
                for y in 0..h {
                    r.scanline666(y, &mut out).unwrap();
                }
            }
        }
    }
}
#[test]
fn crystal_mesh_has_no_background_holes() {
    // The fallback is magenta. All interior facet colors are blue/green;
    // no rendered pixel should be the exact magenta fallback.
    for seed in 0..12 {
        let mut cfg = Config::new(Style::Crystal, seed);
        cfg.palette = Palette::new(
            [255, 0, 255],
            [0, 40, 90],
            [0, 90, 200],
            [0, 200, 130],
            [0, 255, 255],
        );
        cfg.dither = false;
        let r = Renderer::new(cfg, 80, 60).unwrap();
        let mut row = [Rgb666::default(); 80];
        for y in 0..60 {
            r.scanline666(y, &mut row).unwrap();
            assert!(!row.iter().any(|p| *p == Rgb666 { r: 63, g: 0, b: 63 }));
        }
    }
}
