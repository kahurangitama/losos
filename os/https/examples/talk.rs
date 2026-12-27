//! Greetings of mail servers with the phone's own TLS: `cargo run -p sc-https --example talk -- host:port ...`
use sc_hal::Http;
use sc_https::{Link, Memory, Stream};
use std::io::{ErrorKind, Read, Write};
use std::time::{Duration, Instant, UNIX_EPOCH};

struct Socket(std::net::TcpStream);
fn now(r: std::io::Result<usize>) -> Option<usize> {
    match r {
        Err(e) if e.kind() == ErrorKind::WouldBlock => None,
        r => Some(r.unwrap_or(0)),
    }
}
impl Link for Socket {
    fn recv(&mut self, to: &mut [u8]) -> Option<usize> {
        now(self.0.read(to))
    }
    fn send(&mut self, data: &[u8]) -> Option<usize> {
        now(self.0.write(data))
    }
}

fn talk(to: &str) -> String {
    let Some((host, port)) = to.split_once(':') else { return "no port".into() };
    let Some(at) = std::net::ToSocketAddrs::to_socket_addrs(to).ok().and_then(|mut a| a.next()) else { return "no address".into() };
    let Ok(s) = std::net::TcpStream::connect_timeout(&at, Duration::from_secs(8)) else { return "no connection".into() };
    s.set_nonblocking(true).unwrap();
    let mut seed = [0; 32];
    std::fs::File::open("/dev/urandom").unwrap().read_exact(&mut seed).unwrap();
    let mut memory = Box::new(Memory::new());
    let mut s = Stream::start(&mut memory, Socket(s), host, UNIX_EPOCH.elapsed().unwrap().as_secs(), seed).unwrap();
    let (mut buf, mut all, start, mut asked) = ([0; 512], String::new(), Instant::now(), false);
    while start.elapsed().as_secs() < 12 {
        match s.recv(&mut buf) {
            Http::Waiting => std::thread::sleep(Duration::from_millis(2)),
            Http::Data(n) => {
                all += &String::from_utf8_lossy(&buf[..n]);
                if !asked && all.ends_with("\r\n") {
                    asked = true;
                    s.send(if port == "993" { b"a1 CAPABILITY\r\n" } else { b"EHLO phone.invalid\r\n" });
                    all += "    > ";
                } else if asked && (all.contains("\r\na1 ") || all.contains("\r\n250 ")) {
                    break;
                }
            }
            end => {
                all += &format!("{end:?}");
                break;
            }
        }
    }
    all
}

fn main() {
    let all: Vec<_> = std::env::args().skip(1).map(|to| std::thread::spawn(move || (talk(&to), to))).collect();
    for t in all {
        let (said, to) = t.join().unwrap();
        println!("== {to}\n{said}");
    }
}
