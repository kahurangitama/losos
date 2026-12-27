//! Downloads over HTTPS. TLS 1.3 only; a server that cannot prove who it is gets nothing, and there is no way around that. Web pages
//! (`page`) may also come over `http://`, where nothing is proved: whoever asks for them has to say so to the user.
//!
//! The caller brings the bytes to the server and back ([`Link`]), the time, the randomness and the [`Memory`], and polls.
#![cfg_attr(not(test), no_std)]

mod head;
mod rng;
mod roots;
mod rsa;
#[cfg(test)]
mod tests;
#[cfg(any(test, feature = "trial"))]
pub mod trial;
mod seal;
mod stream;
mod trust;
pub use seal::{open, seal, SEALED};
pub use stream::Stream;

use core::cell::RefCell;
use core::convert::Infallible;
use core::future::{poll_fn, Future};
use core::mem::MaybeUninit;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};
use embedded_tls::{Aes128GcmSha256, TlsConfig, TlsConnection, TlsContext};
use pki_types::TrustAnchor;
use head::Body;
use sc_hal::{Http, HttpProblem as Problem, Want};

/// An open connection to the server. Neither call waits: `None` = nothing now, `Some(0)` = closed.
pub trait Link {
    fn recv(&mut self, to: &mut [u8]) -> Option<usize>;
    fn send(&mut self, data: &[u8]) -> Option<usize>;
}

/// A link made of two functions.
pub struct Calls {
    pub recv: fn(&mut [u8]) -> Option<usize>,
    pub send: fn(&[u8]) -> Option<usize>,
}
impl Link for Calls {
    fn recv(&mut self, to: &mut [u8]) -> Option<usize> {
        (self.recv)(to)
    }
    fn send(&mut self, data: &[u8]) -> Option<usize> {
        (self.send)(data)
    }
}

/// Stir `sample` into `pool`: whoever does not know every sample does not know the pool.
#[inline(never)]
pub fn mix(pool: &mut [u8; 32], sample: &[u8]) {
    use sha2::{Digest, Sha256};
    *pool = Sha256::new().chain_update(*pool).chain_update(sample).finalize().into();
}

struct Wire<L>(L);
impl<L> embedded_io_async::ErrorType for Wire<L> {
    type Error = Infallible;
}
fn ready(n: Option<usize>) -> Poll<Result<usize, Infallible>> {
    n.map_or(Poll::Pending, |n| Poll::Ready(Ok(n)))
}
impl<L: Link> embedded_io_async::Read for Wire<L> {
    async fn read(&mut self, to: &mut [u8]) -> Result<usize, Infallible> {
        poll_fn(|_| ready(self.0.recv(to))).await
    }
}
impl<L: Link> embedded_io_async::Write for Wire<L> {
    async fn write(&mut self, data: &[u8]) -> Result<usize, Infallible> {
        poll_fn(|_| ready(self.0.send(data))).await
    }
    async fn flush(&mut self) -> Result<(), Infallible> {
        Ok(())
    }
}

/// What was decrypted and not taken yet.
struct Pipe {
    data: [u8; 512],
    at: usize,
    len: usize,
    /// The server has proved who it is, and nobody else can read along.
    secured: bool,
}

/// Room for the state of one download, on every machine we run on.
const PLACE: usize = 1024;
/// Longest record of TLS 1.3 and what the library needs around it.
const RECORD: usize = 16640;

/// Everything a download needs: 31 KB on the phone.
pub struct Memory {
    wish: RefCell<stream::Wish>,
    record: [u8; RECORD],
    out: [u8; 1024],
    leaf: [u8; trust::LEAF],
    pipe: RefCell<Pipe>,
    place: [MaybeUninit<u64>; PLACE],
}
impl Memory {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self {
            wish: RefCell::new(stream::Wish::NONE),
            record: [0; RECORD],
            out: [0; 1024],
            leaf: [0; trust::LEAF],
            pipe: RefCell::new(Pipe { data: [0; 512], at: 0, len: 0, secured: false }),
            place: [MaybeUninit::uninit(); PLACE],
        }
    }
    /// Make it in borrowed memory, without a copy on the stack.
    ///
    /// # Safety
    /// `place` is aligned to 8 bytes, has room for a `Memory` and belongs to nobody else as long as the result is used.
    pub unsafe fn at<'a>(place: *mut u8) -> &'a mut Self {
        let m = place.cast::<Self>();
        // SAFETY: promised by the caller; all fields are plain numbers, for which 0 is valid, and an unborrowed `RefCell`
        unsafe {
            m.write_bytes(0, 1);
            (&raw mut (*m).pipe).write(RefCell::new(Pipe { data: [0; 512], at: 0, len: 0, secured: false }));
            (&raw mut (*m).wish).write(RefCell::new(stream::Wish::NONE));
            &mut *m
        }
    }
}

/// Host and path of an `https://` address; the port is always 443.
pub fn parts(url: &str) -> Option<(&str, &str)> {
    split(url, "https://")
}

/// The same for an address of a web page: also the port, which is 80 for `http://`.
pub fn page_parts(url: &str) -> Option<(&str, &str, u16)> {
    let secure = parts(url).map(|(h, p)| (h, p, 443));
    secure.or_else(|| split(url, "http://").map(|(h, p)| (h, p, 80)))
}

fn split<'a>(url: &'a str, scheme: &str) -> Option<(&'a str, &'a str)> {
    let rest = url.strip_prefix(scheme)?;
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let fine = |s: &str| s.bytes().all(|b| b.is_ascii_graphic());
    let name = host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    (!host.is_empty() && name && fine(path) && url.len() <= 512).then_some((host, if path.is_empty() { "/" } else { path }))
}

/// One file on its way. Dropping it drops the connection.
pub struct Download<'a> {
    job: Pin<&'a mut (dyn Future<Output = Result<(), Problem>> + 'a)>,
    pipe: &'a RefCell<Pipe>,
    end: Option<Result<(), Problem>>,
}

impl<'a> Download<'a> {
    /// Ask over `link` for `url` from byte `from` on. `now` is in seconds since 1970; **`seed` must be unpredictable**: with a
    /// known seed anybody can read the connection.
    pub fn start(memory: &'a mut Memory, link: impl Link + 'a, url: &'a str, from: u32, now: u64, seed: [u8; 32]) -> Result<Self, Problem> {
        Self::start_with(&roots::ROOTS, memory, link, url, from, now, seed)
    }

    /// `start` for the phone: compiled here, with the settings of this crate.
    #[inline(never)]
    pub fn over(memory: &'a mut Memory, link: Calls, url: &'a str, from: u32, now: u64, seed: [u8; 32]) -> Result<Self, Problem> {
        Self::start(memory, link, url, from, now, seed)
    }

    /// `over` for a web page (`Platform::http_page`).
    #[inline(never)]
    pub fn page(memory: &'a mut Memory, link: Calls, url: &'a str, want: Want, now: u64, seed: [u8; 32]) -> Result<Self, Problem> {
        Self::page_over(memory, link, url, want, now, seed)
    }

    /// `page` over any link.
    pub fn page_over(memory: &'a mut Memory, link: impl Link + 'a, url: &'a str, want: Want, now: u64, seed: [u8; 32]) -> Result<Self, Problem> {
        if url.starts_with("http://") {
            return Self::plain(memory, link, url, want);
        }
        Self::start_as(&roots::ROOTS, memory, link, url, Part::All(want), now, seed)
    }

    /// Without TLS. `secured` never becomes true.
    fn plain(memory: &'a mut Memory, link: impl Link + 'a, url: &'a str, want: Want) -> Result<Self, Problem> {
        let (host, path, _) = page_parts(url).ok_or(Problem::Address)?;
        let Memory { pipe, place, .. } = memory;
        *pipe.get_mut() = Pipe { data: [0; 512], at: 0, len: 0, secured: false };
        let pipe = &*pipe;
        let job = put(place, async move {
            let mut link = Wire(link);
            ask(&mut link, host, path, Part::All(want)).await?;
            page(&mut link, &mut [0; 512], want, pipe).await
        });
        Ok(Self { job, pipe, end: None })
    }

    fn start_with(
        roots: &'a [TrustAnchor<'static>], memory: &'a mut Memory, link: impl Link + 'a, url: &'a str, from: u32, now: u64, seed: [u8; 32],
    ) -> Result<Self, Problem> {
        Self::start_as(roots, memory, link, url, Part::From(from), now, seed)
    }

    fn start_as(
        roots: &'a [TrustAnchor<'static>], memory: &'a mut Memory, link: impl Link + 'a, url: &'a str, part: Part, now: u64, seed: [u8; 32],
    ) -> Result<Self, Problem> {
        let (host, path) = parts(url).ok_or(Problem::Address)?;
        let Memory { record, out, leaf, pipe, place, .. } = memory;
        *pipe.get_mut() = Pipe { data: [0; 512], at: 0, len: 0, secured: false };
        let pipe = &*pipe;
        let trust = trust::Trust::new(host, now, roots, rng::Rng::new(seed), leaf);
        let job = put(place, get(Wire(link), record, out, trust, path, part, pipe));
        Ok(Self { job, pipe, end: None })
    }

    pub fn secured(&self) -> bool {
        self.pipe.borrow().secured
    }

    /// Goes on as far as it can without waiting. The secret arithmetic at the beginning is not divided: some calls take long.
    pub fn poll(&mut self, to: &mut [u8]) -> Http {
        if self.pipe.borrow().len == 0 {
            self.go();
        }
        let mut pipe = self.pipe.borrow_mut();
        let n = pipe.len.min(to.len());
        if n > 0 {
            to[..n].copy_from_slice(&pipe.data[pipe.at..pipe.at + n]);
            (pipe.at, pipe.len) = (pipe.at + n, pipe.len - n);
            return Http::Data(n);
        }
        match self.end {
            None => Http::Waiting,
            Some(Ok(())) => Http::End,
            Some(Err(p)) => Http::Failed(p),
        }
    }

    fn go(&mut self) {
        if self.end.is_none() {
            if let Poll::Ready(end) = self.job.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                self.end = Some(end);
            }
        }
    }
}
impl Drop for Download<'_> {
    fn drop(&mut self) {
        // SAFETY: `put` made it, nobody else drops it, and it is not used afterwards.
        unsafe { core::ptr::drop_in_place(self.job.as_mut().get_unchecked_mut()) }
    }
}

/// Moves `job` into `place`, where it stays until it is dropped.
fn put<'a, F: Future<Output = Result<(), Problem>> + 'a>(
    place: &'a mut [MaybeUninit<u64>], job: F,
) -> Pin<&'a mut (dyn Future<Output = Result<(), Problem>> + 'a)> {
    const { assert!(size_of::<F>() <= PLACE * 8 && align_of::<F>() <= 8) }
    let to = place.as_mut_ptr() as *mut F;
    // SAFETY: large enough and aligned (above), borrowed for as long as the job lives, never moved from here.
    unsafe {
        to.write(job);
        Pin::new_unchecked(&mut *to)
    }
}

/// What of the address is asked for.
#[derive(Clone, Copy)]
enum Part {
    /// A file, from this byte on.
    From(u32),
    /// A web page or a picture, however long.
    All(Want),
}

/// The talk with a server, encrypted or not.
trait Talk {
    async fn hear(&mut self, to: &mut [u8]) -> Result<usize, ()>;
    async fn say(&mut self, data: &[u8]) -> Result<usize, ()>;
    async fn said(&mut self) -> Result<(), ()>;
}
impl<L: Link> Talk for Tls<'_, L> {
    async fn hear(&mut self, to: &mut [u8]) -> Result<usize, ()> {
        self.read(to).await.map_err(|_| ())
    }
    async fn say(&mut self, data: &[u8]) -> Result<usize, ()> {
        self.write(data).await.map_err(|_| ())
    }
    async fn said(&mut self) -> Result<(), ()> {
        self.flush().await.map_err(|_| ())
    }
}
impl<L: Link> Talk for Wire<L> {
    async fn hear(&mut self, to: &mut [u8]) -> Result<usize, ()> {
        poll_fn(|_| ready(self.0.recv(to))).await.map_err(|_| ())
    }
    async fn say(&mut self, data: &[u8]) -> Result<usize, ()> {
        match poll_fn(|_| ready(self.0.send(data))).await {
            Ok(n) if n > 0 => Ok(n),
            _ => Err(()),
        }
    }
    async fn said(&mut self) -> Result<(), ()> {
        Ok(())
    }
}

/// The request.
async fn ask(to: &mut impl Talk, host: &str, path: &str, part: Part) -> Result<(), Problem> {
    let mut digits = [0; 10];
    let (more, range) = match part {
        Part::From(from) => ("\r\nRange: bytes=", head::decimal(from, &mut digits)),
        Part::All(Want::Page) => ("\r\nUser-Agent: Mozilla/5.0 (Mobile; text) LosOS\r\nAccept: text/html, text/*;q=0.8\r\nAccept-Language: uk, en;q=0.8\r\nAccept-Encoding: identity", ""),
        Part::All(Want::Picture) => ("\r\nUser-Agent: Mozilla/5.0 (Mobile; text) LosOS\r\nAccept: image/jpeg, image/png, image/x-icon, image/bmp\r\nAccept-Encoding: identity", ""),
    };
    let dash = if matches!(part, Part::From(_)) { "-" } else { "" };
    for part in ["GET ", path, " HTTP/1.1\r\nHost: ", host, more, range, dash, "\r\nConnection: close\r\n\r\n"] {
        let mut part = part.as_bytes();
        while !part.is_empty() {
            let n = to.say(part).await.map_err(|_| Problem::Network)?;
            part = &part[n..];
        }
    }
    to.said().await.map_err(|_| Problem::Network)
}

async fn get<L: Link>(
    link: Wire<L>, record: &mut [u8], out: &mut [u8], mut trust: trust::Trust<'_>, path: &str, part: Part, pipe: &RefCell<Pipe>,
) -> Result<(), Problem> {
    let host = trust.host;
    let mut tls = secure(link, record, out, &mut trust, pipe).await?;
    ask(&mut tls, host, path, part).await?;
    let mut buf = [0; 512];
    let from = match part {
        Part::From(from) => from,
        Part::All(want) => return page(&mut tls, &mut buf, want, pipe).await,
    };
    let mut head = head::Head::new(from);
    let mut left = None;
    while left != Some(0) {
        let n = tls.read(&mut buf).await.map_err(|_| Problem::Network)?;
        let mut data = &buf[..n];
        while left.is_none() {
            let Some((&b, rest)) = data.split_first() else { break };
            data = rest;
            left = head.push(b)?;
        }
        let Some(l) = &mut left else { continue };
        let n = data.len().min(*l as usize);
        *l -= n as u32;
        hand_over(&data[..n], pipe).await;
    }
    Ok(())
}

/// Give at most a pipe full to the caller, once it has taken what was there.
async fn hand_over(data: &[u8], pipe: &RefCell<Pipe>) {
    if data.is_empty() {
        return;
    }
    poll_fn(|_| if pipe.borrow().len == 0 { Poll::Ready(()) } else { Poll::Pending }).await;
    let mut p = pipe.borrow_mut();
    p.data[..data.len()].copy_from_slice(data);
    (p.at, p.len) = (0, data.len());
}

type Tls<'a, L> = TlsConnection<'a, Wire<L>, Aes128GcmSha256>;

/// Shake hands. Nothing can be said to a server before it has proved who it is.
async fn secure<'a, L: Link + 'a>(link: Wire<L>, record: &'a mut [u8], out: &'a mut [u8], trust: &mut trust::Trust<'_>, pipe: &RefCell<Pipe>) -> Result<Tls<'a, L>, Problem> {
    let config = TlsConfig::new().with_server_name(trust.host).enable_rsa_signatures();
    let mut tls: Tls<'a, L> = TlsConnection::new(link, record, out);
    let opened = tls.open(TlsContext::new(&config, &mut *trust)).await;
    if let Some(p) = trust.problem {
        return Err(p);
    }
    opened.map_err(|_| Problem::Network)?;
    if !trust.proved {
        return Err(Problem::Untrusted);
    }
    pipe.borrow_mut().secured = true;
    Ok(tls)
}

/// The answer to a request for a web page or a picture.
async fn page(from: &mut impl Talk, buf: &mut [u8; 512], want: Want, pipe: &RefCell<Pipe>) -> Result<(), Problem> {
    let mut head = head::PageHead::new(want);
    let mut body = None;
    loop {
        let n = match from.hear(buf).await {
            // the end before the page was whole
            Ok(0) if body != Some(Body::Open) => return Err(Problem::Network),
            Ok(n) => n,
            // without a length the end of the connection is the end of the page
            Err(_) if body == Some(Body::Open) => return Ok(()),
            Err(_) => return Err(Problem::Network),
        };
        let mut data = &buf[..n];
        while body.is_none() {
            let Some((&b, rest)) = data.split_first() else { break };
            data = rest;
            body = match head.push(b) {
                Err(Problem::Moved) => {
                    hand_over(&head.place.0[..head.place.1], pipe).await;
                    return Err(Problem::Moved);
                }
                other => other?,
            };
        }
        match &mut body {
            None => {}
            Some(Body::Open) if n == 0 => return Ok(()),
            Some(Body::Open) => hand_over(data, pipe).await,
            Some(Body::Length(left)) => {
                let n = data.len().min(*left as usize);
                *left -= n as u32;
                let end = *left == 0;
                hand_over(&data[..n], pipe).await;
                if end {
                    return Ok(());
                }
            }
            Some(Body::Chunks(chunks)) => {
                while !data.is_empty() {
                    let Some((part, rest)) = chunks.next(data)? else { return Ok(()) };
                    hand_over(part, pipe).await;
                    data = rest;
                }
                // the end may be the last byte that came
                if chunks.next(&[])?.is_none() {
                    return Ok(());
                }
            }
        }
    }
}
