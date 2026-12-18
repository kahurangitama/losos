//! PNG -> SEXY icon (square RGB565, little-endian). Icons are opaque: a pixel with alpha below 255 is an error,
//! there is no colour key and no transparency. The packer never resizes; the author supplies every size.

pub fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 & 0xF8) << 8) | ((g as u16 & 0xFC) << 3) | (b as u16 >> 3)
}

/// Convert a PNG that is exactly `side` x `side` pixels and fully opaque.
pub fn png_to_icon(bytes: &[u8], side: usize) -> Result<Vec<u8>, String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut rd = dec.read_info().map_err(|e| format!("PNG: {e}"))?;
    let mut buf = vec![0u8; rd.output_buffer_size()];
    let info = rd.next_frame(&mut buf).map_err(|e| format!("PNG: {e}"))?;
    if (info.width as usize, info.height as usize) != (side, side) {
        return Err(format!("icon must be {side}x{side}, is {}x{}", info.width, info.height));
    }
    let (n, has_alpha, gray) = match info.color_type {
        png::ColorType::Rgba => (4, true, false),
        png::ColorType::Rgb => (3, false, false),
        png::ColorType::GrayscaleAlpha => (2, true, true),
        png::ColorType::Grayscale => (1, false, true),
        png::ColorType::Indexed => return Err("indexed PNG was not expanded".into()),
    };
    let mut out = Vec::with_capacity(side * side * 2);
    for px in buf[..info.buffer_size()].chunks_exact(n) {
        if has_alpha && px[n - 1] != 255 {
            return Err("icons must be opaque (a pixel has alpha < 255); fill the corners and the background".into());
        }
        let (r, g, b) = if gray { (px[0], px[0], px[0]) } else { (px[0], px[1], px[2]) };
        out.extend_from_slice(&rgb565(r, g, b).to_le_bytes());
    }
    Ok(out)
}
