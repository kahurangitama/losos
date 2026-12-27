pub mod elf;
pub mod img;
pub mod input;
pub mod lang;
pub mod fatimg;
pub mod flash;
pub mod pinmap;
pub mod plan;
pub mod store;

use sc_abi::{build_resources, crc32, Category, Kind, DATA_RES, FLAG_DATA, MAX_SCREENS, Header, Hole, Meta, FLAG_HOLES, FLAG_LZMA, FLAG_RESOURCES, FLAG_SIM_NATIVE, HEADER_SIZE, MAX_HOLES, ICON_RES_BASE, ICON_SIDES, icon_bytes, RES_AUDIO, RES_BINARY, RES_BITMAP, RES_FONT, RES_TEXT, Version};
use std::collections::HashMap;
use std::path::Path;

pub use img::png_to_icon;

/// Everything an app package needs besides the executable; loaded from the app's `metadata.json`.
///
/// ```json
/// {
///   "id": "com.example.calculator",      // required, [a-z0-9._-], 1..=47
///   "name": "Calculator",                // required, 1..=47 bytes
///   "vendor": "example",                 // optional
///   "version": "1.0.0",                 // optional, needed for the store; raise it with every change
///   "min_os": "0.4.0",                  // optional: the oldest OS it runs on
///   "about": { "en": "...", "uk": "..." }, // optional: what it is, for the store
///   "languages": ["en", "uk"],           // optional: what the app speaks, main one first; needs min_os 0.9.2
///   "kind": "app",                       // optional: "app", or an extension: "language", "input", "wallpaper"
///   "category": "office",                // optional: "games", "media", "office", "tools", "internet", "other"
///   "screens": ["240x320"],              // optional: the displays it is made for
///   "shots": "shots",                    // optional, not in the package: directory with 1.png, 2.png... of the first display
///   "schemes": ["calc"],                 // optional: intent schemes the app handles
///   "permissions": ["display.direct"],   // optional: serious abilities the user is asked to allow
///   "icons": "icons",                    // optional directory with 24.png and 48.png, RGBA, transparent outside the shape
///   "resources": [ { "id": 1, "type": "binary", "file": "data.bin" } ]   // optional; ids 0xFFF0 and up reserved
/// }
/// ```
/// Relative paths are resolved against the directory of the JSON file.
#[derive(Debug, Default, Clone)]
pub struct AppSpec {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub version: Version,
    pub min_os: Version,
    /// Language to text. Not part of the package.
    pub about: HashMap<String, String>,
    /// Codes of the languages the app speaks, its main one first.
    pub languages: Vec<String>,
    pub kind: Kind,
    pub category: Category,
    /// Width and height of the displays it is made for.
    pub screens: Vec<(u16, u16)>,
    /// Kind, category and displays go into the package, which an OS before 0.9.3 refuses.
    pub tells: bool,
    /// Pictures of it at work: width, height, RGB565. Not part of the package.
    pub shots: Vec<(u16, u16, Vec<u8>)>,
    pub schemes: Vec<String>,
    /// `perm::*` bits the app asks for (manifest: `"permissions": ["display.direct"]`).
    pub permissions: u32,
    /// RGB565+A8 icons, one per `ICON_SIDES` entry in that order, if the app has any. Both or none.
    pub icons: Option<Vec<Vec<u8>>>,
    /// Extra resources `(id, type, data)`.
    pub resources: Vec<(u16, u8, Vec<u8>)>,
}

fn res_type(s: &str) -> Result<u8, String> {
    Ok(match s {
        "bitmap" => RES_BITMAP,
        "audio" => RES_AUDIO,
        "font" => RES_FONT,
        "binary" => RES_BINARY,
        "text" => RES_TEXT,
        _ => return Err(format!("unknown resource type '{s}' (bitmap|audio|font|binary|text)")),
    })
}

impl AppSpec {
    /// Parse `metadata.json` text; `base` is the directory relative files are read from.
    pub fn from_json(text: &str, base: &Path) -> Result<Self, String> {
        use serde_json::Value;
        let v: Value = serde_json::from_str(text).map_err(|e| format!("metadata.json: {e}"))?;
        let obj = v.as_object().ok_or("metadata.json: top level must be an object")?;
        const KNOWN: [&str; 15] = ["id", "name", "vendor", "version", "min_os", "about", "languages", "kind", "category", "screens", "shots", "schemes", "permissions", "icons", "resources"];
        if let Some(k) = obj.keys().find(|k| !KNOWN.contains(&k.as_str())) {
            return Err(format!("metadata.json: unknown key '{k}'"));
        }
        let string = |k: &str, required: bool| -> Result<String, String> {
            match obj.get(k) {
                Some(Value::String(s)) => Ok(s.clone()),
                None if !required => Ok(String::new()),
                None => Err(format!("metadata.json: missing '{k}'")),
                _ => Err(format!("metadata.json: '{k}' must be a string")),
            }
        };
        let mut spec = AppSpec { id: string("id", true)?, name: string("name", true)?, vendor: string("vendor", false)?, ..Default::default() };
        for (key, to) in [("version", &mut spec.version), ("min_os", &mut spec.min_os)] {
            let s = string(key, false)?;
            if !s.is_empty() {
                *to = Version::parse(&s).ok_or_else(|| format!("metadata.json: '{key}' must be like 1.2.3"))?;
            }
        }
        if let Some(a) = obj.get("about") {
            for (lang, text) in a.as_object().ok_or("metadata.json: 'about' must be an object")? {
                let text = text.as_str().filter(|t| !t.chars().any(|c| c.is_control())).ok_or("metadata.json: 'about' must be one line of text per language")?;
                spec.about.insert(lang.clone(), text.to_string());
            }
        }
        if let Some(ls) = obj.get("languages") {
            for l in ls.as_array().filter(|l| !l.is_empty()).ok_or("metadata.json: 'languages' must be a list of codes")? {
                spec.languages.push(l.as_str().ok_or("metadata.json: languages must be strings")?.to_string());
            }
            // an older system refuses the whole package, so the store has to know
            if spec.min_os < Version::parse("0.9.2").unwrap() {
                return Err("metadata.json: 'languages' needs \"min_os\": \"0.9.2\" or later".into());
            }
        }
        let kind = string("kind", false)?;
        if !kind.is_empty() {
            spec.kind = Kind::from_name(&kind).ok_or_else(|| format!("metadata.json: unknown kind '{kind}'"))?;
        }
        let category = string("category", false)?;
        if !category.is_empty() {
            let all: Vec<&str> = Category::ALL.iter().map(|c| c.1).collect();
            spec.category = Category::from_name(&category).ok_or_else(|| format!("metadata.json: unknown category '{category}' (known: {})", all.join(", ")))?;
        }
        if let Some(ls) = obj.get("screens") {
            for l in ls.as_array().filter(|l| !l.is_empty() && l.len() <= MAX_SCREENS).ok_or("metadata.json: 'screens' must be a list of 1 to 8 sizes")? {
                let size = l.as_str().and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                spec.screens.push(size.filter(|&(w, h)| w > 0 && h > 0).ok_or("metadata.json: a screen must be like \"240x320\"")?);
            }
        }
        spec.tells = ["kind", "category", "screens"].iter().any(|k| obj.contains_key(*k));
        if spec.tells && spec.min_os < Version::parse("0.9.3").unwrap() {
            return Err("metadata.json: 'kind', 'category' and 'screens' need \"min_os\": \"0.9.3\" or later".into());
        }
        if let Some(d) = obj.get("shots") {
            let dir = base.join(d.as_str().ok_or("metadata.json: 'shots' must be a directory path")?);
            for n in 1..=sc_store::MAX_SHOTS {
                let file = dir.join(format!("{n}.png"));
                if !file.exists() {
                    break;
                }
                let png = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
                spec.shots.push(img::png_to_frame(&png).map_err(|e| format!("{}: {e}", file.display()))?);
            }
            if spec.shots.is_empty() {
                return Err(format!("{}: no 1.png", dir.display()));
            }
        }
        if let Some(sc) = obj.get("schemes") {
            for s in sc.as_array().ok_or("metadata.json: 'schemes' must be an array")? {
                spec.schemes.push(s.as_str().ok_or("metadata.json: schemes must be strings")?.to_string());
            }
        }
        if let Some(ps) = obj.get("permissions") {
            for p in ps.as_array().ok_or("metadata.json: 'permissions' must be an array")? {
                let name = p.as_str().ok_or("metadata.json: permissions must be strings")?;
                spec.permissions |= sc_abi::perm::from_name(name).ok_or_else(|| {
                    let all: Vec<&str> = sc_abi::perm::TABLE.iter().map(|(n, _)| *n).collect();
                    format!("metadata.json: unknown permission '{name}' (known: {})", all.join(", "))
                })?;
            }
        }
        let read = |rel: &str| std::fs::read(base.join(rel)).map_err(|e| format!("{}: {e}", base.join(rel).display()));
        if let Some(i) = obj.get("icons") {
            let dir = i.as_str().ok_or("metadata.json: 'icons' must be a directory path")?;
            let mut all = vec![];
            for side in ICON_SIDES {
                let rel = format!("{dir}/{side}.png");
                all.push(png_to_icon(&read(&rel)?, side).map_err(|e| format!("{rel}: {e}"))?);
            }
            spec.icons = Some(all);
        }
        if let Some(rs) = obj.get("resources") {
            for r in rs.as_array().ok_or("metadata.json: 'resources' must be an array")? {
                let id = r.get("id").and_then(Value::as_u64).and_then(|x| u16::try_from(x).ok()).ok_or("resource: 'id' must be 0..=65535")?;
                if id >= ICON_RES_BASE {
                    return Err("resource ids from 0xFFF0 up are reserved for the icons".into());
                }
                let kind = res_type(r.get("type").and_then(Value::as_str).ok_or("resource: missing 'type'")?)?;
                let file = r.get("file").and_then(Value::as_str).ok_or("resource: missing 'file'")?;
                spec.resources.push((id, kind, read(file)?));
            }
        }
        // Validate identity now so errors point at the JSON, not at the packer.
        spec.meta().map_err(|e| format!("metadata.json: {e:?} (check lengths and character sets)"))?;
        Ok(spec)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_json(&text, path.parent().unwrap_or(Path::new(".")))
    }

    /// The metadata section.
    fn meta(&self) -> Result<Vec<u8>, sc_abi::HeaderError> {
        let refs = |v: &'_ [String]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (schemes, langs) = (refs(&self.schemes), refs(&self.languages));
        let (schemes, langs): (Vec<&str>, Vec<&str>) = (schemes.iter().map(|s| s.as_str()).collect(), langs.iter().map(|s| s.as_str()).collect());
        let about = self.tells.then_some((self.kind, self.category, &self.screens[..]));
        Meta::build_about(&self.id, &self.name, &self.vendor, &schemes, self.permissions, (self.version, self.min_os), &langs, about)
    }
}

/// What was packaged (printed by the CLI).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub code: u32,
    pub data: u32,
    pub bss: u32,
    pub relocs: u32,
    pub resources: u32,
    pub total: u32,
    /// Bytes of the executable in the file, and holes in it.
    pub stored: u32,
    pub holes: u32,
    /// Executable + BSS: RAM the app image needs (heap/stack are OS policy).
    pub ram: u32,
}

struct Exec {
    image: Vec<u8>,
    code: u32,
    bss: u32,
    entry: u32,
    relocs: Vec<u32>,
    flags: u8,
}

/// Shorter runs of zeros stay in the file.
const HOLE_MIN: usize = 256;
/// RAM for an app on the phone, which vendor/ergo/e281/map.x asserts. Image and BSS must fit in it, and while the app is loaded the packed
/// and the unpacked executable together. Tried from RAM, a build leaves about 1.4 MiB.
const ARENA: usize = 2 << 20;

/// The longest runs of zeros, in order.
fn holes(image: &[u8]) -> Vec<Hole> {
    let mut found: Vec<Hole> = vec![];
    let mut at = 0usize;
    for run in image.chunk_by(|a, b| (*a == 0) == (*b == 0)) {
        let (from, to) = (at.next_multiple_of(4), (at + run.len()) & !3);
        if run[0] == 0 && to >= from + HOLE_MIN {
            found.push(Hole { at: from as u32, len: (to - from) as u32 });
        }
        at += run.len();
    }
    found.sort_by_key(|h| std::cmp::Reverse(h.len));
    found.truncate(MAX_HOLES);
    found.sort_by_key(|h| h.at);
    found
}

/// The executable as it goes into the file, with the packing section before it; the holes; the flags.
fn squeeze(image: &[u8]) -> Result<(Vec<u8>, Vec<Hole>, u8), String> {
    if image.is_empty() {
        return Ok((vec![], vec![], 0)); // for the simulator, or only data
    }
    let holes = holes(image);
    let (mut body, mut at) = (vec![], 0);
    for h in &holes {
        body.extend_from_slice(&image[at..h.at as usize]);
        at = (h.at + h.len) as usize;
    }
    body.extend_from_slice(&image[at..]);
    let mut packed = vec![0; body.len() + body.len() / 8 + 64];
    let n = sc_lzma::pack(&body, &mut packed, &mut vec![0; 1 << 16], &mut vec![0; sc_lzma::WINDOW], 1000).ok_or("the executable cannot be packed")?;
    if body.len().next_multiple_of(32) + n.next_multiple_of(32) > ARENA {
        return Err("the packed and the unpacked executable do not fit the phone's memory together".into());
    }
    let flags = FLAG_LZMA | if holes.is_empty() { 0 } else { FLAG_HOLES };
    let stored = &packed[..n];
    let mut out: Vec<u8> = [stored.len() as u32, crc32(0, &body), holes.len() as u32].iter().flat_map(|v| v.to_le_bytes()).collect();
    out.extend(holes.iter().flat_map(|h| [h.at, h.len]).flat_map(|v| v.to_le_bytes()));
    out.extend_from_slice(stored);
    Ok((out, holes, flags))
}

fn pack(spec: &AppSpec, x: Exec) -> Result<(Vec<u8>, Report), String> {
    let merr = |e| format!("metadata: {e:?}");
    let meta_bytes = spec.meta().map_err(merr)?;
    let mut items: Vec<(u16, u8, &[u8])> = vec![];
    if let Some(icons) = &spec.icons {
        if icons.len() != ICON_SIDES.len() {
            return Err("an app ships both icon sizes or none".into());
        }
        for (i, (icon, side)) in icons.iter().zip(ICON_SIDES).enumerate() {
            if icon.len() != icon_bytes(side) {
                return Err(format!("the {side}x{side} icon must be {} bytes of RGB565 + A8", icon_bytes(side)));
            }
            items.push((ICON_RES_BASE + i as u16, RES_BITMAP, icon));
        }
    }
    for (id, kind, d) in &spec.resources {
        items.push((*id, *kind, d));
    }
    // No resources at all: no section, flag clear.
    let res = if items.is_empty() { vec![] } else { build_resources(&items).map_err(|e| format!("resources: {e:?}"))? };
    let (exec, holes, packing) = squeeze(&x.image)?;
    let hdr = Header {
        flags: x.flags | packing | if items.is_empty() { 0 } else { FLAG_RESOURCES },
        total_size: 0,
        entry_offset: x.entry,
        code_size: x.code,
        data_size: x.image.len() as u32 - x.code,
        bss_size: x.bss,
        reloc_count: x.relocs.len() as u32,
    };
    if hdr.mem_size().is_none_or(|n| n as usize > ARENA) {
        return Err(format!("the app needs {} bytes of memory (image and BSS), the phone has {ARENA}", x.image.len() as u64 + x.bss as u64));
    }
    let total = HEADER_SIZE + meta_bytes.len() + exec.len() + x.relocs.len() * 4 + res.len();
    let hdr = Header { total_size: u32::try_from(total).map_err(|_| "package larger than 4 GiB")?, ..hdr };
    let mut hb = [0u8; HEADER_SIZE];
    hdr.write(&mut hb);
    let mut out = hb.to_vec();
    out.extend_from_slice(&meta_bytes);
    out.extend_from_slice(&exec);
    for r in &x.relocs {
        out.extend_from_slice(&r.to_le_bytes());
    }
    out.extend_from_slice(&res);
    // Validate our own output with the exact code the device runs.
    let h = Header::parse(&out, out.len() as u32).map_err(|e| format!("self-check: {e:?}"))?;
    let read = |at: u32, b: &mut [u8]| out.get(at as usize..at as usize + b.len()).map(|s| b.copy_from_slice(s)).is_some();
    let lay = h.layout(meta_bytes.len() as u32, read).map_err(|e| format!("self-check: {e:?}"))?;
    let rep = Report {
        code: hdr.code_size,
        data: hdr.data_size,
        bss: hdr.bss_size,
        relocs: hdr.reloc_count,
        resources: res.len() as u32,
        total: out.len() as u32,
        stored: lay.stored,
        holes: holes.len() as u32,
        ram: h.mem_size().unwrap_or(0),
    };
    Ok((out, rep))
}

/// Package for the simulator; `index` selects a host-native entry.
pub fn sim_app(spec: &AppSpec, index: u32) -> Result<Vec<u8>, String> {
    let x = Exec { image: vec![], code: 0, bss: 0, entry: index, relocs: vec![], flags: FLAG_SIM_NATIVE };
    pack(spec, x).map(|p| p.0)
}

/// Package without code: `data` is a language pack or a text entry module, as the kind of `spec` says.
pub fn data_app(spec: &AppSpec, data: &[u8]) -> Result<Vec<u8>, String> {
    let ok = match spec.kind {
        Kind::Language => sc_abi::LangPack::parse(data).is_some() && data.len() <= sc_abi::LANG_MAX,
        Kind::Input => data.first_chunk().is_some_and(|h| sc_abi::InputHeader::parse(*h).is_some()),
        _ => return Err("only a language or text entry is a package of data".into()),
    };
    if !ok || spec.resources.iter().any(|r| r.0 == DATA_RES) {
        return Err(format!("not what a package of the kind '{}' needs", spec.kind.name()));
    }
    let mut spec = spec.clone();
    spec.resources.push((DATA_RES, RES_BINARY, data.to_vec()));
    let x = Exec { image: vec![], code: 0, bss: 0, entry: 0, relocs: vec![], flags: FLAG_DATA };
    pack(&spec, x).map(|p| p.0)
}

/// Package a linked ARM ELF (see `elf::parse`).
pub fn elf_app(spec: &AppSpec, elf_bytes: &[u8]) -> Result<(Vec<u8>, Report), String> {
    let img = elf::parse(elf_bytes)?;
    let bss = img.mem_size - img.bytes.len() as u32;
    let x = Exec { code: img.code_size, bss, entry: img.entry, relocs: img.relocs, image: img.bytes, flags: 0 };
    pack(spec, x)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An app with `image` bytes that hardly pack and `bss` bytes.
    fn app(len: usize, bss: u32) -> Result<Report, String> {
        let spec = AppSpec { id: "test.big".into(), name: "Big".into(), ..Default::default() };
        let mut x = 1u32;
        let image = std::iter::repeat_with(|| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        });
        let image: Vec<u8> = image.take(len).collect();
        pack(&spec, Exec { code: image.len() as u32, image, bss, entry: 0, relocs: vec![], flags: 0 }).map(|p| p.1)
    }

    #[test]
    fn an_app_may_use_the_whole_arena_but_no_more() {
        let image = 4096;
        let room = (ARENA - image) as u32;
        assert_eq!(app(image, room).unwrap().ram as usize, ARENA);
        assert!(app(image, room + 4).err().unwrap().contains("image and BSS"));
    }

    #[test]
    fn packed_and_unpacked_must_fit_together() {
        assert!(app(700 << 10, 0).is_ok()); // refused with an arena of 1 MiB
        assert!(app(1100 << 10, 0).err().unwrap().contains("together"));
    }
}
