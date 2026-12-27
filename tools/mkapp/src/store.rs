//! The folder a web server hands out as the app store (`docs/STORE.md`), and a small server for this computer.

use crate::AppSpec;
use ed25519_dalek::{Signer, SigningKey};
use sc_abi::{crc32, find_resource, icon_bytes, meta_size, Header, Meta, FLAG_SIGNED, HEADER_SIZE, ICON_RES_BASE, ICON_SIDES, SIGN_SIZE};
use sha2::Digest;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;

/// Languages of the list; phones with another language take the first one.
pub const LANGS: [&str; 2] = ["en", "uk"];

/// Private key from the PEM file `openssl genpkey -algorithm ed25519` writes.
pub fn read_key(pem: &str) -> Result<SigningKey, String> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    // PKCS#8 around a 32 byte Ed25519 seed
    const HEAD: [u8; 16] = [0x30, 0x2e, 2, 1, 0, 0x30, 5, 6, 3, 0x2b, 0x65, 0x70, 4, 0x22, 4, 0x20];
    let bad = || "not an unencrypted Ed25519 private key in PEM".to_string();
    let (mut bits, mut n, mut der) = (0u32, 0, vec![]);
    for c in pem.lines().filter(|l| !l.starts_with("-----")).flat_map(|l| l.trim().bytes()).filter(|c| *c != b'=') {
        bits = bits << 6 | ALPHABET.iter().position(|a| *a == c).ok_or_else(bad)? as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            der.push((bits >> n) as u8);
        }
    }
    let seed: [u8; 32] = der.strip_prefix(&HEAD).and_then(|s| s.try_into().ok()).ok_or_else(bad)?;
    Ok(SigningKey::from_bytes(&seed))
}

/// The same package with a signature at its end.
pub fn sign(cvr: &[u8], key: &SigningKey) -> Result<Vec<u8>, String> {
    let hdr = Header::parse(cvr, cvr.len() as u32).map_err(|e| format!("{e:?}"))?;
    let end = hdr.content_end() as usize;
    let hdr = Header { flags: hdr.flags | FLAG_SIGNED, total_size: (end + SIGN_SIZE) as u32, ..hdr };
    let mut out = cvr[..end].to_vec();
    hdr.write((&mut out[..HEADER_SIZE]).try_into().unwrap());
    let mut hash = sc_store::hasher();
    hash.update(&out);
    out.extend_from_slice(&key.sign(&hash.finalize()).to_bytes());
    Ok(out)
}

fn meta(cvr: &[u8]) -> Result<Meta<'_>, String> {
    let e = |e| format!("{e:?}");
    let n = meta_size([cvr[HEADER_SIZE], cvr[HEADER_SIZE + 1]]).map_err(e)? as usize;
    Meta::parse(cvr.get(HEADER_SIZE..HEADER_SIZE + n).ok_or("cut off")?).map_err(e)
}

/// The icon of the size `ICON_SIDES[which]`, all transparent if the app has none.
fn icon(cvr: &[u8], which: usize) -> Result<Vec<u8>, String> {
    let e = |e| format!("{e:?}");
    let hdr = Header::parse(cvr, cvr.len() as u32).map_err(e)?;
    let read = |at: u32, b: &mut [u8]| cvr.get(at as usize..at as usize + b.len()).map(|s| b.copy_from_slice(s)).is_some();
    let res = hdr.layout(meta(cvr)?.size as u32, read).map_err(e)?.res_off;
    let mut out = vec![0; icon_bytes(ICON_SIDES[which])];
    if hdr.has_resources() {
        if let Some((at, size)) = find_resource(hdr.content_end() - res, ICON_RES_BASE + which as u16, |o, b| read(res + o, b)).map_err(e)? {
            if size as usize != out.len() || !read(res + at, &mut out) {
                return Err("bad icon".into());
            }
        }
    }
    Ok(out)
}

/// As the phone unpacks it.
fn squeeze(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut packed = vec![0; data.len() + data.len() / 8 + 64];
    let n = sc_lzma::pack(data, &mut packed, &mut vec![0; 1 << 16], &mut vec![0; sc_lzma::WINDOW], 1000).ok_or("does not pack")?;
    packed.truncate(n);
    Ok(packed)
}

/// Half as wide and high: each pixel the mean of four.
fn thumb((w, h, px): &(u16, u16, Vec<u8>)) -> Result<Vec<u8>, String> {
    let (w, h) = (*w as usize, *h as usize);
    if (w / 2, h / 2) != sc_store::THUMB {
        return Err(format!("the pictures must be {}x{}", sc_store::THUMB.0 * 2, sc_store::THUMB.1 * 2));
    }
    let at = |x: usize, y: usize| u16::from_le_bytes([px[(y * w + x) * 2], px[(y * w + x) * 2 + 1]]) as u32;
    let mut out = vec![];
    for y in (0..h).step_by(2) {
        for x in (0..w).step_by(2) {
            let mean = |shift: u32, mask: u32| ([(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(i, j)| at(x + i, y + j) >> shift & mask).sum::<u32>() + 2) / 4;
            out.extend(((mean(11, 31) << 11 | mean(5, 63) << 5 | mean(0, 31)) as u16).to_le_bytes());
        }
    }
    Ok(out)
}

/// Files of the store, path and contents: signed `apps`, one list per language, the icons, and for the page of each app its `media`.
pub fn build(apps: &[Vec<u8>], specs: &[AppSpec], key: &SigningKey) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut files = vec![];
    let mut rows = LANGS.map(|_| String::new());
    let mut icons = vec![];
    if apps.len() > sc_store::MAX_APPS {
        return Err(format!("more than {} apps", sc_store::MAX_APPS));
    }
    let mut apps: Vec<(Meta, &Vec<u8>)> = apps.iter().map(|a| Ok((meta(a)?, a))).collect::<Result<_, String>>()?;
    apps.sort_by_key(|(m, _)| m.name);
    for (m, cvr) in &apps {
        let e = |t: &str| format!("{}: {t}", m.id);
        if m.version.0 == 0 {
            return Err(e("no \"version\" in metadata.json"));
        }
        let spec = specs.iter().find(|s| s.id == m.id).ok_or_else(|| e("no metadata.json with this id"))?;
        let signed = sign(cvr, key).map_err(|t| e(&t))?;
        for (rows, lang) in rows.iter_mut().zip(LANGS) {
            let about = spec.about.get(lang).ok_or_else(|| e(&format!("no \"about\" in '{lang}'")))?;
            let langs: Vec<String> = m.languages().map(|l| String::from_utf8_lossy(&l).trim_end_matches('\0').to_string()).collect();
            let screens: Vec<String> = m.screens().map(|(w, h)| format!("{w}x{h}")).collect();
            write!(rows, "{}\t{}\t{}\t{}\t{:x}\t", m.id, m.version, m.min_os, signed.len(), m.permissions).unwrap();
            writeln!(rows, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{about}", m.kind as u8, m.category as u8, langs.join(","), screens.join(","), spec.shots.len(), m.vendor, m.name).unwrap();
        }
        icons.extend(icon(cvr, 0).map_err(|t| e(&t))?);
        let mut media = icon(cvr, 1).map_err(|t| e(&t))?;
        for (n, shot) in spec.shots.iter().enumerate() {
            media.extend(thumb(shot).map_err(|t| e(&t))?);
            files.push((format!("media/{}-{}-{}.bin", m.id, m.version, n + 1), squeeze(&shot.2).map_err(|t| e(&t))?));
        }
        files.push((format!("media/{}-{}.bin", m.id, m.version), squeeze(&media).map_err(|t| e(&t))?));
        files.push((format!("apps/{}-{}.cvr", m.id, m.version), signed));
    }
    let packed = squeeze(&icons)?;
    for (rows, lang) in rows.iter().zip(LANGS) {
        let list = format!("CAVIAR 2 {:08x}\n{rows}end\n", crc32(0, &packed)).into_bytes();
        // read it with the code of the phone
        if sc_store::List::parse(&list).is_none_or(|l| l.len() != apps.len()) || list.len() > sc_store::LIST_MAX {
            return Err(format!("the list in '{lang}' is not valid (too many apps, an id twice, or longer than {} bytes)", sc_store::LIST_MAX));
        }
        files.push((format!("{lang}.txt"), list));
    }
    files.push(("icons.bin".into(), packed));
    Ok(files)
}

/// Write the files, drop apps that are gone. Returns apps whose contents changed under the same version: phones that have
/// them will not notice.
pub fn write(dir: &Path, files: &[(String, Vec<u8>)]) -> Result<Vec<String>, String> {
    let e = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let mut old = HashMap::new();
    for (sub, ends) in [("apps", "cvr"), ("media", "bin")] {
        let folder = dir.join(sub);
        std::fs::create_dir_all(&folder).map_err(|x| e(&folder, x))?;
        for f in std::fs::read_dir(&folder).map_err(|x| e(&folder, x))?.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|x| x == ends)) {
            if sub == "apps" {
                old.insert(format!("apps/{}", f.file_name().unwrap().to_string_lossy()), std::fs::read(&f).map_err(|x| e(&f, x))?);
            }
            std::fs::remove_file(&f).map_err(|x| e(&f, x))?;
        }
    }
    for (name, data) in files {
        let p = dir.join(name);
        std::fs::write(&p, data).map_err(|x| e(&p, x))?;
    }
    Ok(files.iter().filter(|(n, d)| old.get(n).is_some_and(|o| o != d)).map(|(n, _)| n.clone()).collect())
}

/// Hand out `dir` to whoever connects, until the program ends. Knows `GET` and `Range: bytes=N-`.
pub fn serve(dir: &Path, at: TcpListener) {
    for s in at.incoming().flatten() {
        let dir = dir.to_path_buf();
        std::thread::spawn(move || answer(&dir, s));
    }
}

fn answer(dir: &Path, mut s: TcpStream) -> Option<()> {
    let mut lines = BufReader::new(s.try_clone().ok()?.take(8192)).lines().map_while(Result::ok);
    let first = lines.next()?;
    let (mut from, mut ranged) = (0usize, false);
    for l in lines.by_ref().take_while(|l| !l.is_empty()) {
        if let Some(n) = l.to_ascii_lowercase().strip_prefix("range: bytes=").and_then(|r| r.strip_suffix('-')?.parse().ok()) {
            (from, ranged) = (n, true);
        }
    }
    let path = first.strip_prefix("GET /").and_then(|r| r.split(' ').next()).unwrap_or("..");
    // nothing outside the folder
    let plain = path.split('/').all(|p| !p.is_empty() && !p.starts_with('.')) && !path.contains(['\\', '%', ':']);
    let data = plain.then(|| std::fs::read(dir.join(path)).ok()).flatten();
    let (status, body) = match &data {
        None => ("404 Not Found", &[][..]),
        Some(d) if from >= d.len().max(1) => ("416 Range Not Satisfiable", &[][..]),
        Some(d) => (if ranged { "206 Partial Content" } else { "200 OK" }, &d[from..]),
    };
    println!("{path} from {from}: {status}, {} bytes", body.len());
    let mut head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    if ranged && !body.is_empty() {
        write!(head, "Content-Range: bytes {from}-{}/{}\r\n", from + body.len() - 1, from + body.len()).ok()?;
    }
    s.write_all(format!("{head}\r\n").as_bytes()).ok()?;
    s.write_all(body).ok()
}
