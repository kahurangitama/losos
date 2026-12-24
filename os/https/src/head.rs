//! The lines before the file.
use crate::Problem;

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
}
