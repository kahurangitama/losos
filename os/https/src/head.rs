//! The lines before the file.
use crate::Problem;
use sc_hal::Want;

pub fn decimal(mut n: u32, to: &mut [u8; 10]) -> &str {
    let mut at = to.len();
    loop {
        at -= 1;
        to[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            return core::str::from_utf8(&to[at..]).unwrap_or("0");
        }
    }
}

/// The value of the line if it has this name.
fn value<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let (n, v) = line.split_once(':')?;
    n.eq_ignore_ascii_case(name).then(|| v.trim())
}

/// Takes the answer byte by byte. Of a long line only the beginning counts.
pub struct Head {
    from: u32,
    line: [u8; 64],
    len: usize,
    status: Option<u16>,
    size: Option<u32>,
    /// First byte that the server says it sends.
    start: Option<u32>,
}

impl Head {
    pub fn new(from: u32) -> Self {
        Self { from, line: [0; 64], len: 0, status: None, size: None, start: None }
    }

    /// After the last line, the number of bytes to come.
    pub fn push(&mut self, b: u8) -> Result<Option<u32>, Problem> {
        if b != b'\n' {
            if let Some(to) = self.line.get_mut(self.len) {
                *to = b;
                self.len += 1;
            }
            return Ok(None);
        }
        let line = core::str::from_utf8(&self.line[..self.len]).unwrap_or("?").trim_end();
        self.len = 0;
        let Some(status) = self.status else {
            let status = line.strip_prefix("HTTP/1.").and_then(|l| l.split(' ').nth(1)).and_then(|s| s.parse().ok());
            self.status = Some(status.ok_or(Problem::Answer(0))?);
            return Ok(None);
        };
        if line.is_empty() {
            let from = match status {
                200 => 0,
                206 => self.start.ok_or(Problem::Answer(0))?,
                _ => return Err(Problem::Answer(status)),
            };
            return if from == self.from { self.size.map(Some).ok_or(Problem::Answer(0)) } else { Err(Problem::Answer(0)) };
        }
        if let Some(v) = value(line, "content-length") {
            self.size = Some(v.parse().map_err(|_| Problem::Answer(0))?);
        } else if let Some(v) = value(line, "content-range") {
            self.start = v.strip_prefix("bytes ").and_then(|v| v.split('-').next()).and_then(|v| v.parse().ok());
        } else if value(line, "transfer-encoding").is_some() || value(line, "content-encoding").is_some() {
            return Err(Problem::Answer(0));
        }
        Ok(None)
    }
}

/// How the end of a page is found.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Body {
    /// So many bytes more.
    Length(u32),
    Chunks(Chunks),
    /// Until the server closes the connection.
    Open,
}

/// Longest address that is followed.
pub const PLACE: usize = 512;

/// [`Head`] for a web page or a picture: any answer of the wanted kind, and where it went if it moved.
pub struct PageHead {
    line: [u8; PLACE + 16],
    len: usize,
    status: Option<u16>,
    body: Body,
    want: Want,
    fits: bool,
    pub place: ([u8; PLACE], usize),
}

impl PageHead {
    pub fn new(want: Want) -> Self {
        Self { line: [0; PLACE + 16], len: 0, status: None, body: Body::Open, want, fits: true, place: ([0; PLACE], 0) }
    }

    /// After the last line, how the page comes; `Problem::Moved` if it is at `place`.
    pub fn push(&mut self, b: u8) -> Result<Option<Body>, Problem> {
        if b != b'\n' {
            // one byte too many tells that the line was longer
            if let Some(to) = self.line.get_mut(self.len) {
                *to = b;
                self.len += 1;
            }
            return Ok(None);
        }
        let whole = self.len < self.line.len();
        let line = core::str::from_utf8(&self.line[..self.len]).unwrap_or("?").trim_end();
        self.len = 0;
        let Some(status) = self.status else {
            let status = line.strip_prefix("HTTP/1.").and_then(|l| l.split(' ').nth(1)).and_then(|s| s.parse().ok());
            self.status = Some(status.ok_or(Problem::Answer(0))?);
            return Ok(None);
        };
        if line.is_empty() {
            return match status {
                // an announcement before the answer
                100..=199 => {
                    self.status = None;
                    Ok(None)
                }
                200 if self.fits => Ok(Some(self.body)),
                200 => Err(Problem::Answer(415)),
                301 | 302 | 303 | 307 | 308 if self.place.1 > 0 => Err(Problem::Moved),
                _ => Err(Problem::Answer(status)),
            };
        }
        if let Some(v) = value(line, "content-length") {
            if self.body == Body::Open {
                self.body = Body::Length(v.parse().map_err(|_| Problem::Answer(0))?);
            }
        } else if let Some(v) = value(line, "transfer-encoding") {
            if !v.eq_ignore_ascii_case("chunked") {
                return Err(Problem::Answer(0));
            }
            self.body = Body::Chunks(Chunks::new());
        } else if let Some(v) = value(line, "content-encoding") {
            if !v.eq_ignore_ascii_case("identity") {
                return Err(Problem::Answer(0));
            }
        } else if let Some(v) = value(line, "content-type") {
            let kind = v.split(';').next().unwrap_or("").trim().as_bytes();
            let has = |what: &[u8]| kind.windows(what.len()).any(|w| w.eq_ignore_ascii_case(what));
            self.fits = match self.want {
                Want::Page => has(b"text/") || has(b"xml") || has(b"json"),
                // some servers do not know what an icon is
                Want::Picture => (has(b"image/") || has(b"octet-stream")) && !has(b"svg"),
            };
        } else if let Some(v) = value(line, "location").filter(|v| whole && v.len() <= PLACE) {
            self.place.0[..v.len()].copy_from_slice(v.as_bytes());
            self.place.1 = v.len();
        }
        Ok(None)
    }
}

/// Takes the lengths out of a page that comes in pieces.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Chunks {
    left: u32,
    at: At,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum At {
    /// In the number before a piece; whether it has a digit yet.
    Size(bool),
    /// In the rest of that line.
    Rest,
    Data,
    /// In the empty line behind a piece.
    Gap,
    End,
}

impl Chunks {
    pub fn new() -> Self {
        Self { left: 0, at: At::Size(false) }
    }

    /// The next bytes of the page in `data`, and what is behind them; `None` at the end of the page.
    pub fn next<'a>(&mut self, mut data: &'a [u8]) -> Result<Option<(&'a [u8], &'a [u8])>, Problem> {
        loop {
            if self.at == At::End {
                return Ok(None);
            }
            if self.at == At::Data {
                let n = data.len().min(self.left as usize);
                self.left -= n as u32;
                if self.left == 0 {
                    self.at = At::Gap;
                }
                return Ok(Some(data.split_at(n)));
            }
            let Some((&b, rest)) = data.split_first() else { return Ok(Some((&[], &[]))) };
            data = rest;
            self.at = match (self.at, b) {
                (At::Size(any), _) if b.is_ascii_hexdigit() => {
                    let digit = (b as char).to_digit(16).unwrap_or(0);
                    if any && self.left >> 28 != 0 {
                        return Err(Problem::Answer(0));
                    }
                    self.left = self.left << 4 | digit;
                    At::Size(true)
                }
                (At::Size(true) | At::Rest, b'\n') if self.left == 0 => At::End,
                (At::Size(true) | At::Rest, b'\n') => At::Data,
                (At::Size(true) | At::Rest, _) => At::Rest,
                (At::Gap, b'\n') => At::Size(false),
                (At::Gap, b'\r') => At::Gap,
                _ => return Err(Problem::Answer(0)),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(from: u32, text: &str) -> Result<Option<u32>, Problem> {
        let mut h = Head::new(from);
        for b in text.bytes() {
            if let Some(n) = h.push(b)? {
                return Ok(Some(n));
            }
        }
        Ok(None)
    }

    #[test]
    fn answers() {
        let long = "x".repeat(300);
        assert_eq!(head(0, &format!("HTTP/1.1 200 OK\r\nX: {long}\r\ncontent-LENGTH: 12\r\n\r\n")), Ok(Some(12)));
        assert_eq!(head(5, "HTTP/1.1 206 Partial\r\nContent-Range: bytes 5-9/10\r\nContent-Length: 5\r\n\r\n"), Ok(Some(5)));
        // the whole file although a part was asked for, another part, no length
        assert_eq!(head(5, "HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n"), Err(Problem::Answer(0)));
        assert_eq!(head(5, "HTTP/1.1 206 P\r\nContent-Range: bytes 0-9/10\r\nContent-Length: 10\r\n\r\n"), Err(Problem::Answer(0)));
        assert_eq!(head(0, "HTTP/1.1 200 OK\r\n\r\n"), Err(Problem::Answer(0)));
        assert_eq!(head(0, "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"), Err(Problem::Answer(0)));
        assert_eq!(head(0, "HTTP/1.1 404 Not Found\r\nContent-Length: 1\r\n\r\n"), Err(Problem::Answer(404)));
        assert_eq!(head(0, "SSH-2.0\r\n"), Err(Problem::Answer(0)));
        assert_eq!(head(0, "HTTP/1.1 200 OK\r\nContent-Length: 1"), Ok(None));
    }

    #[test]
    fn numbers() {
        for n in [0, 7, 10, u32::MAX] {
            assert_eq!(decimal(n, &mut [0; 10]), n.to_string());
        }
    }

    fn page(text: &str) -> (Result<Option<Body>, Problem>, String) {
        let mut h = PageHead::new(Want::Page);
        let mut r = Ok(None);
        for b in text.bytes() {
            r = h.push(b);
            if !matches!(r, Ok(None)) {
                break;
            }
        }
        (r, String::from_utf8(h.place.0[..h.place.1].to_vec()).unwrap())
    }

    #[test]
    fn pages() {
        assert_eq!(page("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\r\n").0, Ok(Some(Body::Open)));
        assert_eq!(page("HTTP/1.1 103 Early\r\nLink: x\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 7\r\n\r\n").0, Ok(Some(Body::Length(7))));
        // the pieces count, whatever the length says
        assert!(matches!(page("HTTP/1.1 200 OK\r\nTransfer-Encoding: Chunked\r\nContent-Length: 7\r\n\r\n").0, Ok(Some(Body::Chunks(_)))));
        assert_eq!(page("HTTP/1.1 200 OK\r\nContent-Type: image/png\r\n\r\n").0, Err(Problem::Answer(415)));
        assert_eq!(page("HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\n\r\n").0, Err(Problem::Answer(0)));
        assert_eq!(page("HTTP/1.1 404 No\r\n\r\n").0, Err(Problem::Answer(404)));
        assert_eq!(page("HTTP/1.1 301 Moved\r\nLocation: https://a.b/c\r\n\r\n"), (Err(Problem::Moved), "https://a.b/c".into()));
        assert_eq!(page("HTTP/1.1 301 Moved\r\n\r\n").0, Err(Problem::Answer(301)));
        let long = "x".repeat(PLACE + 1);
        assert_eq!(page(&format!("HTTP/1.1 302 Moved\r\nLocation: /{long}\r\n\r\n")).0, Err(Problem::Answer(302)));
    }

    #[test]
    fn pieces_of_a_page_however_they_are_cut() {
        let all = b"5\r\nhello\r\n1;x=y\r\n \r\n00B\r\nbig\r\nworld!\r\n0\r\n\r\n";
        for cut in 1..all.len() {
            let (mut c, mut page, mut end) = (Chunks::new(), vec![], false);
            for mut part in all.chunks(cut) {
                while !part.is_empty() && !end {
                    match c.next(part).unwrap() {
                        Some((data, rest)) => {
                            page.extend_from_slice(data);
                            part = rest;
                        }
                        None => end = true,
                    }
                }
            }
            assert!(end && page == b"hello big\r\nworld!", "{cut}");
        }
        for bad in ["x\r\n", "\r\n", "123456789\r\n", "1\r\nab"] {
            let (mut c, mut data) = (Chunks::new(), bad.as_bytes());
            let mut failed = false;
            while !data.is_empty() && !failed {
                match c.next(data) {
                    Ok(Some((_, rest))) => data = rest,
                    Ok(None) => break,
                    Err(_) => failed = true,
                }
            }
            assert!(failed, "{bad:?}");
        }
    }
}
