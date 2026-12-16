//! PNG -> SEXY icon (32x32 RGB565, little-endian).
//! Transparent pixels (alpha < 128) become the colour key `ICON_KEY` (magenta 0xF81F).

pub const ICON_SIDE: usize = 32;
pub const ICON_BYTES: usize = ICON_SIDE * ICON_SIDE * 2;
pub const ICON_KEY: u16 = 0xF81F;

pub fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 & 0xF8) << 8) | ((g as u16 & 0xFC) << 3) | (b as u16 >> 3)
}

pub fn png_to_icon(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut rd = dec.read_info().map_err(|e| format!("PNG: {e}"))?;
    let mut buf = vec![0u8; rd.output_buffer_size()];
    let info = rd.next_frame(&mut buf).map_err(|e| format!("PNG: {e}"))?;
    if (info.width as usize, info.height as usize) != (ICON_SIDE, ICON_SIDE) {
        return Err(format!("icon must be {ICON_SIDE}x{ICON_SIDE}, is {}x{}", info.width, info.height));
    }
    let (n, has_alpha, gray) = match info.color_type {
        png::ColorType::Rgba => (4, true, false),
        png::ColorType::Rgb => (3, false, false),
        png::ColorType::GrayscaleAlpha => (2, true, true),
        png::ColorType::Grayscale => (1, false, true),
        png::ColorType::Indexed => return Err("indexed PNG was not expanded".into()),
    };
    let mut out = Vec::with_capacity(ICON_BYTES);
    for px in buf[..info.buffer_size()].chunks_exact(n) {
        let (r, g, b) = if gray { (px[0], px[0], px[0]) } else { (px[0], px[1], px[2]) };
        let alpha = if has_alpha { px[n - 1] } else { 255 };
        let mut c = if alpha < 128 { ICON_KEY } else { rgb565(r, g, b) };
        if alpha >= 128 && c == ICON_KEY {
            c ^= 0x0020; // an opaque pixel must never collide with the key
        }
        out.extend_from_slice(&c.to_le_bytes());
    }
    Ok(out)
}
