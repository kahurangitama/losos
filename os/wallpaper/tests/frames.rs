use losos_wallpaper::*;

/// `frame565` draws what `scanline565` draws, except for rounding.
#[test]
fn frames_match_the_scanlines() {
    let mut work = Box::new(Work::new());
    for (w, h) in [(240, 320), (128, 160)] {
        let (mut exact, mut fast) = (vec![0u16; w * h], vec![0u16; w * h]);
        for style in Style::ALL {
            let mut r = Renderer::new(Config::new(style, 42), w, h).unwrap();
            for phase in [0, 9000, 40000] {
                r.set_phase(phase);
                exact.chunks_exact_mut(w).enumerate().for_each(|(y, row)| r.scanline565(y, row).unwrap());
                r.frame565(&mut work, &mut fast).unwrap();
                let levels = |p: u16| [(p >> 11) * 2, p >> 5 & 63, (p & 31) * 2];
                let off = exact.iter().zip(&fast).filter(|(&a, &b)| levels(a).iter().zip(levels(b)).any(|(a, b)| a.abs_diff(b) > 6)).count();
                // a few pixels on the borders between facets belong to the neighbour
                assert!(off * 1000 < w * h, "{} {w}x{h} at {phase}: {off} pixels differ", style.name());
            }
        }
    }
}

#[test]
fn rejects_what_does_not_fit() {
    let r = |w, h| Renderer::new(Config::new(Style::Ocean, 1), w, h).unwrap();
    let mut work = Work::new();
    assert_eq!(r(8, 8).frame565(&mut work, &mut [0; 63]), Err(RenderError::BufferTooShort));
    assert_eq!(r(12, 8).frame565(&mut work, &mut [0; 96]), Err(RenderError::InvalidDimensions));
    assert_eq!(r(248, 8).frame565(&mut work, &mut [0; 1984]), Err(RenderError::InvalidDimensions));
}
