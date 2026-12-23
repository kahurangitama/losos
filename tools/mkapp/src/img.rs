//! PNG -> Caviar icon: a square RGB565 plane (little-endian) followed by an 8-bit alpha plane. An icon has its own shape;
//! transparent pixels are alpha 0 and the edge is anti-aliased. The shell does not clip or mask it. A PNG without an
//! alpha channel is accepted (fully opaque). The packer never resizes; the author supplies every size.

pub fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 & 0xF8) << 8) | ((g as u16 & 0xFC) << 3) | (b as u16 >> 3)
}

/// Convert a PNG that is exactly `side` x `side` pixels. The colour of a fully transparent pixel is stored as 0 so that
/// equal icons give equal bytes whatever the tool left under the alpha.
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
    let mut out = Vec::with_capacity(side * side * 3);
    let mut alpha = Vec::with_capacity(side * side);
    for px in buf[..info.buffer_size()].chunks_exact(n) {
        let a = if has_alpha { px[n - 1] } else { 255 };
        let (r, g, b) = if gray { (px[0], px[0], px[0]) } else { (px[0], px[1], px[2]) };
        let c = if a == 0 { 0 } else { rgb565(r, g, b) };
        out.extend_from_slice(&c.to_le_bytes());
        alpha.push(a);
    }
    if alpha.iter().all(|&a| a == 0) {
        return Err("icon is fully transparent".into());
    }
    out.extend_from_slice(&alpha);
    Ok(out)
}
