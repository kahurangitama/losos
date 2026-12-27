//! As much of CSS as makes a difference on a small screen: colours, sizes, alignment, and what is not to be shown. Only rules for one
//! element by itself count (`p`, `.name`, `#name`, `p.name`); those that depend on others around it are left out.
use crate::html::Attrs;

const RULES: usize = 900;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Decl {
    pub color: Option<u32>,
    pub back: Option<u32>,
    pub hidden: Option<bool>,
    pub bold: Option<bool>,
    /// 0 left, 1 centre, 2 right
    pub align: Option<u8>,
    /// In 1/16 of the size around it, or pixels with bit 15.
    pub size: Option<u16>,
    pub plain_link: bool,
}

impl Decl {
    pub fn over(&mut self, o: &Decl) {
        self.color = o.color.or(self.color);
        self.back = o.back.or(self.back);
        self.hidden = o.hidden.or(self.hidden);
        self.bold = o.bold.or(self.bold);
        self.align = o.align.or(self.align);
        self.size = o.size.or(self.size);
        self.plain_link |= o.plain_link;
    }
}

#[derive(Clone, Copy)]
struct Rule {
    /// Hashes; 0 = any.
    tag: u32,
    class: u32,
    id: u32,
    decl: Decl,
}

pub struct Sheet {
    rules: [Rule; RULES],
    len: usize,
}

/// Of a name, without regard to its letters' size for tags.
pub fn hash(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b.to_ascii_lowercase() as u32).wrapping_mul(0x0100_0193)) | 1
}

impl Sheet {
    #[cfg(test)]
    pub const EMPTY: Self = Self { rules: [Rule { tag: 0, class: 0, id: 0, decl: Decl { color: None, back: None, hidden: None, bold: None, align: None, size: None, plain_link: false } }; RULES], len: 0 };

    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Add the rules of a `<style>`.
    pub fn read(&mut self, mut css: &str) {
        loop {
            css = css.trim_start();
            if let Some(c) = css.strip_prefix("/*") {
                css = c.split_once("*/").map_or("", |c| c.1);
                continue;
            }
            let Some(open) = css.find('{') else { return };
            // `@import ...;` and the like
            if let Some(end) = css[..open].find(';') {
                css = &css[end + 1..];
                continue;
            }
            let head = css[..open].trim();
            css = &css[open + 1..];
            if head.starts_with('@') {
                let screen = head.get(..6).is_some_and(|h| h.eq_ignore_ascii_case("@media")) && small_screen(head);
                let len = block(css);
                // the rules inside, as if they stood outside
                if screen {
                    self.read(&css[..len]);
                }
                css = css.get(len + 1..).unwrap_or("");
                continue;
            }
            let len = css.find('}').unwrap_or(css.len());
            let decl = read_decl(&css[..len]);
            css = css.get(len + 1..).unwrap_or("");
            if decl != Decl::default() {
                head.split(',').for_each(|s| self.add(s.trim(), decl));
            }
        }
    }

    fn add(&mut self, selector: &str, decl: Decl) {
        if selector.is_empty() || selector.contains([' ', '>', '+', '~', ':', '[', '*', '\\', '\n', '\t']) || self.len == RULES {
            return;
        }
        let end = selector.find(['.', '#']).unwrap_or(selector.len());
        let (tag, mut rest) = selector.split_at(end);
        let mut r = Rule { tag: if tag.is_empty() { 0 } else { hash(tag) }, class: 0, id: 0, decl };
        while let Some(kind) = rest.chars().next() {
            let end = rest[1..].find(['.', '#']).map_or(rest.len(), |i| i + 1);
            let place = if kind == '.' { &mut r.class } else { &mut r.id };
            if *place != 0 {
                return; // two classes at once
            }
            *place = hash(&rest[1..end]);
            rest = &rest[end..];
        }
        self.rules[self.len] = r;
        self.len += 1;
    }

    /// What the rules and its own `style` say of an element.
    pub fn of(&self, tag: u32, attrs: Attrs) -> Decl {
        let mut classes = [0u32; 12];
        let mut n = 0;
        for c in attrs.get("class").unwrap_or("").split_ascii_whitespace().take(classes.len()) {
            classes[n] = hash(c);
            n += 1;
        }
        let id = attrs.get("id").map_or(0, hash);
        let mut d = Decl::default();
        // the more exact ones win, whatever their order
        for exact in 0..3 {
            for r in self.rules[..self.len].iter().filter(|r| exact == if r.id != 0 { 2 } else { (r.class != 0) as usize }) {
                if (r.tag == 0 || r.tag == tag) && (r.class == 0 || classes[..n].contains(&r.class)) && (r.id == 0 || r.id == id) {
                    d.over(&r.decl);
                }
            }
        }
        if let Some(own) = attrs.get("style") {
            d.over(&read_decl(own));
        }
        d
    }
}

/// Length of a block up to its `}`.
fn block(css: &str) -> usize {
    let mut depth = 1;
    for (i, b) in css.bytes().enumerate() {
        depth += (b == b'{') as i32 - (b == b'}') as i32;
        if depth == 0 {
            return i;
        }
    }
    css.len()
}

/// Whether a `@media` is for a screen as narrow as ours.
fn small_screen(head: &str) -> bool {
    !["print", "min-width", "min-device-width", "prefers", "speech", "hover", "landscape"].iter().any(|w| head.contains(w))
}

pub fn read_decl(text: &str) -> Decl {
    let mut d = Decl::default();
    for part in text.split(';') {
        let Some((name, value)) = part.split_once(':') else { continue };
        let value = value.trim().trim_end_matches("!important").trim();
        let is = |v: &str| value.eq_ignore_ascii_case(v);
        match name.trim() {
            "color" => d.color = color(value).or(d.color),
            "background-color" => d.back = color(value).or(d.back),
            "background" => d.back = value.split_ascii_whitespace().find_map(color).or(d.back),
            "display" => d.hidden = Some(is("none")),
            "visibility" if is("hidden") => d.hidden = Some(true),
            "font-weight" => d.bold = Some(is("bold") || is("bolder") || value.parse::<u32>().is_ok_and(|w| w >= 600)),
            "text-align" => {
                d.align = match value {
                    "left" | "start" | "justify" => Some(0),
                    "center" => Some(1),
                    "right" | "end" => Some(2),
                    _ => None,
                }
            }
            "text-decoration" | "text-decoration-line" => d.plain_link |= is("none"),
            "font-size" => d.size = size(value).or(d.size),
            _ => {}
        }
    }
    d
}

fn size(v: &str) -> Option<u16> {
    // tenths, without a floating point unit
    let number = |s: &str| {
        let (whole, part) = s.split_once('.').unwrap_or((s, "0"));
        let w: u32 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
        Some(w.min(500) * 10 + part.get(..1)?.parse::<u32>().ok()?)
    };
    if let Some(n) = v.strip_suffix("px") {
        return Some(0x8000 | (number(n)? / 10) as u16);
    }
    if let Some(n) = v.strip_suffix("rem") {
        return Some(0x8000 | (number(n)? * 16 / 10) as u16);
    }
    if let Some(n) = v.strip_suffix("em") {
        return Some((number(n)? * 16 / 10) as u16);
    }
    if let Some(n) = v.strip_suffix('%') {
        return Some((number(n)? * 16 / 1000) as u16);
    }
    match v {
        "small" | "smaller" | "x-small" => Some(13),
        "large" | "larger" => Some(19),
        "x-large" => Some(24),
        _ => None,
    }
}

/// `None` also for what is transparent.
pub fn color(v: &str) -> Option<u32> {
    const NAMES: [(&str, u32); 24] = [
        ("black", 0), ("white", 0xffffff), ("red", 0xff0000), ("green", 0x008000), ("blue", 0x0000ff), ("gray", 0x808080), ("grey", 0x808080), ("silver", 0xc0c0c0),
        ("yellow", 0xffff00), ("orange", 0xffa500), ("navy", 0x000080), ("maroon", 0x800000), ("purple", 0x800080), ("teal", 0x008080), ("olive", 0x808000), ("lime", 0x00ff00),
        ("aqua", 0x00ffff), ("fuchsia", 0xff00ff), ("whitesmoke", 0xf5f5f5), ("lightgray", 0xd3d3d3), ("lightgrey", 0xd3d3d3), ("darkgray", 0xa9a9a9), ("dimgray", 0x696969), ("crimson", 0xdc143c),
    ];
    let v = v.trim();
    if let Some(h) = v.strip_prefix('#') {
        let n = u32::from_str_radix(h, 16).ok()?;
        let wide = |n: u32| (n >> 8 & 15) * 0x110000 | (n >> 4 & 15) * 0x1100 | (n & 15) * 0x11;
        return match h.len() {
            3 => Some(wide(n)),
            4 if n & 15 > 7 => Some(wide(n >> 4)),
            6 => Some(n),
            8 if n & 0xff > 127 => Some(n >> 8),
            _ => None,
        };
    }
    if let Some(list) = v.strip_prefix("rgba(").or_else(|| v.strip_prefix("rgb(")).and_then(|l| l.strip_suffix(')')) {
        let mut parts = list.split([',', ' ', '/']).filter(|p| !p.is_empty());
        let mut n = 0;
        for _ in 0..3 {
            n = n << 8 | parts.next()?.split('.').next()?.parse::<u32>().ok()?.min(255);
        }
        let seen = parts.next().is_none_or(|a| a.starts_with('1') || matches!(a.strip_prefix('0').unwrap_or(a).as_bytes(), [b'.', b'5'..=b'9', ..]));
        return seen.then_some(n);
    }
    NAMES.iter().find(|(n, _)| n.eq_ignore_ascii_case(v)).map(|c| c.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_and_sizes() {
        for (v, c) in [("#fa0", 0xffaa00), ("#12345678", 0), ("#123456ff", 0x123456), ("rgb(1, 2,3)", 0x010203), ("rgba(255,0,0,.9)", 0xff0000), ("White", 0xffffff)] {
            assert_eq!(color(v).unwrap_or(0), c, "{v}");
        }
        for v in ["transparent", "rgba(0,0,0,0)", "var(--x)", "#12", "inherit"] {
            assert_eq!(color(v), None, "{v}");
        }
        assert_eq!([size("12px"), size("1.5em"), size("80%"), size("2rem"), size("calc(1px)")], [Some(0x800c), Some(24), Some(12), Some(0x8020), None]);
    }

    #[test]
    fn rules() {
        let mut s = Box::new(Sheet::EMPTY);
        s.read(
            "@charset 'x'; /* { */ p, .a{color:red} #i{color:#00f;display:none} p.b { background: url(x) #eee; } div p{color:lime} a:hover{color:lime}\
             @media print{ p{display:none} } @media (max-width: 500px) { .m{ display:none } } @media (min-width:900px){ .w{display:none} } h1{text-align:center;font-weight:700}",
        );
        let of = |tag, attrs| s.of(hash(tag), Attrs::new(attrs));
        assert_eq!((of("P", "").color, of("p", "").hidden), (Some(0xff0000), None));
        assert_eq!(of("p", "class='x b'").back, Some(0xeeeeee));
        assert_eq!((of("p", "id=i").color, of("p", "id=i").hidden), (Some(0xff), Some(true)));
        assert_eq!((of("b", "class=m").hidden, of("b", "class=w").hidden), (Some(true), None));
        assert_eq!((of("h1", "").align, of("h1", "").bold), (Some(1), Some(true)));
        assert_eq!(of("p", "id=i style='display:block;color:#fff'").color, Some(0xffffff));
        // cut off anywhere
        let css = "a{color:red}@media x{b{c:d}}/* e";
        (0..css.len()).for_each(|n| s.read(&css[..n]));
    }
}
