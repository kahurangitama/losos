//! `cargo run -p sc-https --example get -- https://host/path [first byte] [seconds to add to the clock]`: the file to stdout.
//! For trying real servers from this computer; the randomness comes from its system.
use sc_https::{parts, Download, Link, Memory};
use sc_hal::Http;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;

struct Tcp(TcpStream, usize);
fn now(r: std::io::Result<usize>) -> Option<usize> {
    match r {
        Err(e) if e.kind() == ErrorKind::WouldBlock => None,
        r => Some(r.unwrap_or(0)),
    }
}
impl Link for Tcp {
    fn recv(&mut self, to: &mut [u8]) -> Option<usize> {
        let n = now(self.0.read(to));
        self.1 += n.unwrap_or(0);
        n
    }
    fn send(&mut self, data: &[u8]) -> Option<usize> {
        now(self.0.write(data))
    }
}
impl Drop for Tcp {
    fn drop(&mut self) {
        eprintln!("{} bytes received", self.1);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| args.get(i).map_or(0, |s| s.parse::<i64>().unwrap());
    let (host, _) = parts(&args[0]).expect("an https:// address");
    let stream = TcpStream::connect((host, 443)).unwrap();
    stream.set_nonblocking(true).unwrap();
    let mut seed = [0; 32];
    std::fs::File::open("/dev/urandom").unwrap().read_exact(&mut seed).unwrap();
    let clock = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64 + number(2);
    let mut memory = Box::new(Memory::new());
    let mut d = Download::start(&mut memory, Tcp(stream, 0), &args[0], number(1) as u32, clock as u64, seed).unwrap();
    let mut buf = [0; 1024];
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < 20 {
        match d.poll(&mut buf) {
            Http::Waiting => std::thread::sleep(std::time::Duration::from_millis(1)),
            Http::Data(n) => std::io::stdout().write_all(&buf[..n]).unwrap(),
            end => return eprintln!("{end:?}"),
        }
    }
    eprintln!("no answer");
}
