//! Addresses: typed ones, links, and where they lead.
use core::str;

pub const MAX: usize = 512;
pub const ROOT: &str = "/www/";
/// The page with the first links; not a file and not on the net.
pub const HOME: &str = "home:";
const WEB: &str = "https://";
/// Nothing is encrypted there, and nobody proves who the server is.
const OPEN: &str = "http://";
const SEARCH: &str = "https://lite.duckduckgo.com/lite/?q=";

/// `home:`, `/www/...` on the card (a folder ends with `/`), or `https://host/...` or `http://host/...`.
#[derive(Clone, Copy)]
pub struct Address {
    bytes: [u8; MAX],
    len: usize,
    /// How far the page is scrolled.
    pub row: usize,
}

impl Address {
    pub const EMPTY: Self = Self { bytes: [0; MAX], len: 0, row: 0 };

    pub fn new(text: &str) -> Option<Self> {
        let mut a = Self::EMPTY;
        a.append(text)?;
        Some(a)
    }
    pub fn text(&self) -> &str {
        str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
    pub fn append(&mut self, text: &str) -> Option<()> {
        let end = self.len + text.len();
        self.bytes.get_mut(self.len..end)?.copy_from_slice(text.as_bytes());
        self.len = end;
        Some(())
    }
    /// `text` with everything escaped that may not stand in an address; `%` stays, it is an escape already.
    fn append_escaped(&mut self, text: &str, keep: fn(u8) -> bool) -> Option<()> {
        for &b in text.as_bytes() {
            if keep(b) {
                *self.bytes.get_mut(self.len)? = b;
                self.len += 1;
            } else {
                let digit = |d: u8| b"0123456789ABCDEF"[d as usize & 15];
                self.bytes.get_mut(self.len..self.len + 3)?.copy_from_slice(&[b'%', digit(b >> 4), digit(b)]);
                self.len += 3;
            }
        }
        Some(())
    }
    pub fn web(&self) -> bool {
        self.secure() || self.text().starts_with(OPEN)
    }
    pub fn secure(&self) -> bool {
        self.text().starts_with(WEB)
    }
    fn scheme(&self) -> &'static str {
        if self.secure() { WEB } else { OPEN }
    }
    /// The server's name.
    pub fn host(&self) -> &str {
        if !self.web() {
            return "";
        }
        let rest = &self.text()[self.scheme().len()..];
        &rest[..rest.find('/').unwrap_or(rest.len())]
    }
    /// What stands behind `https://`.
    pub fn short(&self) -> &str {
        if self.web() { self.text()[self.scheme().len()..].trim_end_matches('/') } else { self.text() }
    }
    /// `short` with the letters its `%D0%9A` stand for.
    pub fn plain<'a>(&self, to: &'a mut [u8; MAX]) -> &'a str {
        unescape(self.short(), to).filter(|t| !t.chars().any(char::is_control)).unwrap_or("")
    }
    /// The same page over the other scheme.
    pub fn other_scheme(&self, secure: bool) -> Option<Self> {
        let mut a = Self::new(if secure { WEB } else { OPEN })?;
        a.append(self.text().get(self.scheme().len()..)?)?;
        Some(a)
    }
    pub fn home(&self) -> bool {
        self.text() == HOME
    }
    pub fn folder(&self) -> bool {
        self.text().starts_with('/') && self.text().ends_with('/')
    }
}

fn in_address(b: u8) -> bool {
    b.is_ascii_graphic() && !matches!(b, b'"' | b'<' | b'>' | b'\\' | b'^' | b'`' | b'{' | b'|' | b'}')
}

/// Start of an address on the net: the host in small letters. No other port, no name and password before the host.
fn site(scheme: &str, host: &str) -> Option<Address> {
    let host = host.strip_suffix(if scheme == WEB { ":443" } else { ":80" }).unwrap_or(host);
    if host.is_empty() || host.len() > 64 || !host.contains('.') || !host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')) {
        return None;
    }
    let mut a = Address::new(scheme)?;
    let from = a.len;
    a.append(host)?;
    a.bytes[from..a.len].make_ascii_lowercase();
    Some(a)
}

/// `host/path?query` without the scheme.
fn on_the_net(scheme: &str, rest: &str) -> Option<Address> {
    let rest = rest.split('#').next()?;
    let (host, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let mut a = site(scheme, host)?;
    if !path.starts_with('/') {
        a.append("/")?;
    }
    a.append_escaped(path, in_address)?;
    Some(a)
}

fn after<'a>(text: &'a str, scheme: &str) -> Option<&'a str> {
    text.get(..scheme.len())?.eq_ignore_ascii_case(scheme).then(|| &text[scheme.len()..])
}

/// An address with a scheme.
fn whole(text: &str) -> Option<Option<Address>> {
    [WEB, OPEN].iter().find_map(|s| after(text, s).map(|rest| on_the_net(s, rest)))
}

/// What the user typed: an address, or words to look for.
pub fn typed(text: &str) -> Option<Address> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(a) = whole(text) {
        return a;
    }
    if !text.contains(char::is_whitespace) {
        if let Some(a) = on_the_net(WEB, text) {
            return Some(a);
        }
    }
    let mut a = Address::new(SEARCH)?;
    a.append_escaped(text, |b| b.is_ascii_alphanumeric())?;
    Some(a)
}

fn hex(byte: u8) -> Option<u8> {
    char::from(byte).to_digit(16).map(|digit| digit as u8)
}

fn unescape<'a>(text: &str, to: &'a mut [u8; MAX]) -> Option<&'a str> {
    let (mut len, mut bytes) = (0, text.bytes());
    while let Some(b) = bytes.next() {
        *to.get_mut(len)? = if b == b'%' { hex(bytes.next()?)? * 16 + hex(bytes.next()?)? } else { b };
        len += 1;
    }
    str::from_utf8(&to[..len]).ok()
}

/// Add `name=value` of a form to an address.
pub fn add_answer(to: &mut Address, name: &str, value: &str) -> Option<()> {
    let first = !to.text().contains('?');
    to.append(if first { "?" } else { "&" })?;
    to.append_escaped(name, |b| b.is_ascii_alphanumeric())?;
    to.append("=")?;
    to.append_escaped(value, |b| b.is_ascii_alphanumeric())
}

/// `address` without what stands behind `?`.
pub fn without_query(address: &Address) -> Address {
    let mut a = *address;
    a.len = a.text().find('?').unwrap_or(a.len);
    a.row = 0;
    a
}

/// The search engine's links lead over its own counter; the real address is in them.
fn real(link: Address) -> Address {
    let direct = || {
        let query = after(link.text(), "https://duckduckgo.com/l/?")?;
        let there = query.split('&').find_map(|p| p.strip_prefix("uddg="))?;
        typed(unescape(there, &mut [0; MAX])?).filter(Address::web)
    };
    direct().unwrap_or(link)
}

/// Where `href`, free of entities, leads from `base`. Pages of the net cannot lead to the card.
pub fn follow(base: &Address, href: &str) -> Option<Address> {
    let href = href.trim();
    if let Some(a) = whole(href) {
        return a.map(real);
    }
    if base.home() {
        return if href == ROOT { Address::new(ROOT) } else { None };
    }
    if !base.web() {
        return on_card(base, href);
    }
    if let Some(rest) = href.strip_prefix("//") {
        return on_the_net(base.scheme(), rest).map(real);
    }
    let href = href.split('#').next()?;
    // `mailto:`, `javascript:` and others
    if href.is_empty() || href.split(['/', '?']).next()?.contains(':') {
        return None;
    }
    let old = base.text();
    let from = base.scheme().len();
    let path_at = from + old[from..].find('/')?;
    let old_path = old[path_at..].split('?').next()?;
    let mut a = Address::new(&old[..path_at])?;
    if href.starts_with('?') {
        a.append(old_path)?;
        a.append_escaped(href, in_address)?;
        return Some(a);
    }
    let (path, query) = href.split_at(href.find('?').unwrap_or(href.len()));
    if !path.starts_with('/') {
        a.append(&old_path[..old_path.rfind('/')?])?;
    }
    // without the empty one before the first `/`
    let mut parts = path.strip_prefix('/').unwrap_or(path).split('/').peekable();
    while let Some(part) = parts.next() {
        let last = parts.peek().is_none();
        match part {
            "." | ".." => {
                if part == ".." && a.len > path_at {
                    a.len = path_at + a.text()[path_at..].rfind('/')?;
                }
                if last {
                    a.append("/")?;
                }
            }
            _ => {
                a.append("/")?;
                a.append_escaped(part, in_address)?;
            }
        }
    }
    a.append_escaped(query, in_address)?;
    Some(real(a))
}

pub fn is_html(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
}

/// A link between files in `/www`; nothing outside it can be reached.
fn on_card(base: &Address, href: &str) -> Option<Address> {
    let href = href.split(['#', '?']).next()?;
    if href.is_empty() {
        return None;
    }
    let mut decoded = [0; MAX];
    let path = unescape(href, &mut decoded)?;
    if path.starts_with("//") || path.bytes().any(|b| b.is_ascii_control() || matches!(b, b':' | b'\\' | b'?' | b'#')) {
        return None;
    }
    let mut a = if path.starts_with('/') {
        Address::new(ROOT)?
    } else {
        Address::new(&base.text()[..base.text().rfind('/')? + 1])?
    };
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if a.len == ROOT.len() {
                    return None;
                }
                a.len = a.text().trim_end_matches('/').rfind('/')? + 1;
            }
            part => {
                a.append(part)?;
                a.append("/")?;
            }
        }
    }
    if !path.ends_with('/') && !matches!(path.rsplit('/').next()?, "." | "..") {
        a.len -= 1;
        if !is_html(a.text()) {
            return None;
        }
    }
    Some(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(base: &str, href: &str) -> Option<String> {
        follow(&Address::new(base).unwrap(), href).map(|a| a.text().into())
    }

    #[test]
    fn typed_addresses_and_words() {
        let t = |s| typed(s).map(|a| a.text().to_string());
        assert_eq!(t(" Example.ORG ").as_deref(), Some("https://example.org/"));
        assert_eq!(t("http://a.b/C?d#e").as_deref(), Some("http://a.b/C?d"));
        assert_eq!(t("a.b?q=1").as_deref(), Some("https://a.b/?q=1"));
        assert_eq!(t("погода Київ").as_deref(), Some("https://lite.duckduckgo.com/lite/?q=%D0%BF%D0%BE%D0%B3%D0%BE%D0%B4%D0%B0%20%D0%9A%D0%B8%D1%97%D0%B2"));
        assert_eq!(t("nokia").as_deref(), Some("https://lite.duckduckgo.com/lite/?q=nokia"));
        assert_eq!((t(""), t("https://user@host.com/"), t("https://a.b:80/")), (None, None, None));
        assert_eq!(t("http://a.b:80").as_deref(), Some("http://a.b/"));
    }

    #[test]
    fn parts_and_answers() {
        let a = Address::new("http://a.b/c?x=1").unwrap();
        assert_eq!((a.host(), a.secure(), a.short()), ("a.b", false, "a.b/c?x=1"));
        assert_eq!(a.other_scheme(true).unwrap().text(), "https://a.b/c?x=1");
        assert_eq!(go("http://a.b/c", "//d.e/f").as_deref(), Some("http://d.e/f"));
        assert_eq!(go("http://a.b/c", "g").as_deref(), Some("http://a.b/g"));
        let mut to = without_query(&a);
        add_answer(&mut to, "q", "чай & k").unwrap();
        add_answer(&mut to, "go", "1").unwrap();
        assert_eq!(to.text(), "http://a.b/c?q=%D1%87%D0%B0%D0%B9%20%26%20k&go=1");
    }

    #[test]
    fn links_on_the_net() {
        let base = "https://a.b/one/two?x=1";
        for (href, to) in [
            ("three", "https://a.b/one/three"),
            ("../three/", "https://a.b/three/"),
            ("../../../x", "https://a.b/x"),
            ("./", "https://a.b/one/"),
            ("/", "https://a.b/"),
            ("/wiki/Київ и", "https://a.b/wiki/%D0%9A%D0%B8%D1%97%D0%B2%20%D0%B8"),
            ("/a%20b?c=/../d#e", "https://a.b/a%20b?c=/../d"),
            ("?y=2", "https://a.b/one/two?y=2"),
            ("//C.d/e", "https://c.d/e"),
            ("HTTP://c.d", "http://c.d/"),
            ("//duckduckgo.com/l/?uddg=https%3A%2F%2Fe.f%2Fg%3Fh%3D1&rut=5", "https://e.f/g?h=1"),
        ] {
            assert_eq!(go(base, href).as_deref(), Some(to), "{href}");
        }
        for href in ["", "#top", "mailto:a@b.c", "javascript:void(0)", "https://", "//localhost/x"] {
            assert_eq!(go(base, href), None, "{href}");
        }
        assert_eq!(go("https://a.b/", "c").as_deref(), Some("https://a.b/c"));
        assert_eq!(go(base, &"x".repeat(MAX)), None);
    }

    #[test]
    fn the_card_stays_apart() {
        assert_eq!(go(HOME, "/www/").as_deref(), Some("/www/"));
        assert_eq!(go(HOME, "/etc/"), None);
        // the same words on a page of the net are a path of that site
        assert_eq!(go("https://a.b/", "/www/").as_deref(), Some("https://a.b/www/"));
        let base = "/www/help/start.html";
        assert_eq!(go(base, "../Tom%20%26%20Jerry.htm").as_deref(), Some("/www/Tom & Jerry.htm"));
        assert_eq!(go(base, "/a&b.html#top").as_deref(), Some("/www/a&b.html"));
        assert_eq!(go(base, "https://example.org").as_deref(), Some("https://example.org/"));
        for href in ["//host/page.htm", "../../top.htm", "/%2e%2e/top.htm", "x%5c..%5ctop.htm", "image.png"] {
            assert_eq!(go(base, href), None, "{href}");
        }
    }
}
