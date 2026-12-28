//! Fetch web pages from this computer with the phone's own HTTPS code: `cargo run -p sc-https --example page -- https://example.org/ ...`
use sc_hal::{Http, HttpProblem, Want};
use sc_https::{page_parts, Download, Link, Memory};
use std::io::{ErrorKind, Read, Write};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct Socket(std::net::TcpStream);
impl Link for Socket {
    fn recv(&mut self, to: &mut [u8]) -> Option<usize> {
        match self.0.read(to) {
            Ok(n) => Some(n),
            Err(e) if e.kind() == ErrorKind::WouldBlock => None,
            Err(_) => Some(0),
        }
    }
    fn send(&mut self, data: &[u8]) -> Option<usize> {
        match self.0.write(data) {
            Ok(n) => Some(n),
            Err(e) if e.kind() == ErrorKind::WouldBlock => None,
            Err(_) => Some(0),
        }
    }
}

fn main() {
    for url in std::env::args().skip(1) {
        let Some((host, _, port)) = page_parts(&url) else { println!("{url}: not an address"); continue };
        let Ok(s) = std::net::TcpStream::connect((host, port)) else { println!("{url}: no connection"); continue };
        s.set_nonblocking(true).unwrap();
        let mut seed = [0; 32];
        std::fs::File::open("/dev/urandom").unwrap().read_exact(&mut seed).unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let mut memory = Memory::new();
        let mut d = Download::page_over(&mut memory, Socket(s), &url, Want::Page, now, seed).unwrap();
        let (mut page, mut buf, start) = (vec![], [0; 2048], Instant::now());
        let end = loop {
            match d.poll(&mut buf) {
                Http::Waiting if start.elapsed() > Duration::from_secs(15) => break "took too long".into(),
                Http::Waiting => std::thread::sleep(Duration::from_millis(1)),
                Http::Data(n) => page.extend_from_slice(&buf[..n]),
                Http::End => break "ok".into(),
                Http::Failed(HttpProblem::Moved) => break format!("moved to {}", String::from_utf8_lossy(&page)),
                Http::Failed(p) => break format!("{p:?}"),
            }
        };
        println!("{url}: {end}, {} bytes", page.len());
        if std::env::var_os("SAVE").is_some() {
            std::fs::write(format!("{host}.html"), &page).unwrap();
        }
    }
}
