//! A secure connection both ways, for protocols where each side speaks in its turn (mail). The same checks as for downloads.
use super::*;

/// What the app wants of the job.
pub(crate) struct Wish {
    say: [u8; 1024],
    len: usize,
    hear: bool,
}
impl Wish {
    pub(crate) const NONE: Self = Wish { say: [0; 1024], len: 0, hear: false };
}

enum Next {
    Say,
    Hear,
}

/// An open connection. It reads only when asked to, so ask only when the server has something to say: what is given to `send` meanwhile
/// waits for that. Dropping it drops the connection.
pub struct Stream<'a> {
    load: Download<'a>,
    wish: &'a RefCell<Wish>,
}

impl<'a> Stream<'a> {
    /// To `host`, over `link`; `now` and `seed` as for `Download::start`.
    pub fn start(memory: &'a mut Memory, link: impl Link + 'a, host: &'a str, now: u64, seed: [u8; 32]) -> Result<Self, Problem> {
        Self::start_with(&roots::ROOTS, memory, link, host, now, seed)
    }

    /// `start` for the phone, compiled here.
    #[inline(never)]
    pub fn over(memory: &'a mut Memory, link: Calls, host: &'a str, now: u64, seed: [u8; 32]) -> Result<Self, Problem> {
        Self::start(memory, link, host, now, seed)
    }

    fn start_with(roots: &'a [TrustAnchor<'static>], memory: &'a mut Memory, link: impl Link + 'a, host: &'a str, now: u64, seed: [u8; 32]) -> Result<Self, Problem> {
        if host.is_empty() || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
            return Err(Problem::Address);
        }
        let Memory { record, out, leaf, pipe, place, wish } = memory;
        *pipe.get_mut() = Pipe { data: [0; 512], at: 0, len: 0, secured: false };
        *wish.get_mut() = Wish::NONE;
        let (pipe, wish) = (&*pipe, &*wish);
        let trust = trust::Trust::new(host, now, roots, rng::Rng::new(seed), leaf);
        let job = put(place, talk(Wire(link), record, out, trust, pipe, wish));
        Ok(Self { load: Download { job, pipe, end: None }, wish })
    }

    pub fn secured(&self) -> bool {
        self.load.secured()
    }

    /// How many bytes were taken; 0 = there is no room now. They leave with the next `recv`, or when there is no more room.
    pub fn send(&mut self, data: &[u8]) -> usize {
        if self.wish.borrow().len == self.wish.borrow().say.len() {
            self.load.go();
        }
        let mut w = self.wish.borrow_mut();
        let n = data.len().min(w.say.len() - w.len);
        let at = w.len;
        w.say[at..at + n].copy_from_slice(&data[..n]);
        w.len += n;
        n
    }

    /// What the server says; `End` = it has closed the connection.
    pub fn recv(&mut self, to: &mut [u8]) -> Http {
        self.wish.borrow_mut().hear = true;
        let r = self.load.poll(to);
        if matches!(r, Http::Data(_)) {
            self.wish.borrow_mut().hear = false;
        }
        r
    }
}

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        // there may have been a password
        self.wish.borrow_mut().say.fill(0);
    }
}

async fn talk<L: Link>(link: Wire<L>, record: &mut [u8], out: &mut [u8], mut trust: trust::Trust<'_>, pipe: &RefCell<Pipe>, wish: &RefCell<Wish>) -> Result<(), Problem> {
    let mut tls = secure(link, record, out, &mut trust, pipe).await?;
    let mut buf = [0; 512];
    loop {
        let next = poll_fn(|_| {
            let w = wish.borrow();
            match () {
                _ if w.len > 0 => Poll::Ready(Next::Say),
                _ if w.hear && pipe.borrow().len == 0 => Poll::Ready(Next::Hear),
                _ => Poll::Pending,
            }
        })
        .await;
        match next {
            Next::Say => {
                let n = {
                    let mut w = wish.borrow_mut();
                    let n = w.len.min(buf.len());
                    buf[..n].copy_from_slice(&w.say[..n]);
                    let end = w.len;
                    w.say.copy_within(n..end, 0);
                    w.len -= n;
                    n
                };
                let mut part = &buf[..n];
                while !part.is_empty() {
                    let n = tls.say(part).await.map_err(|_| Problem::Network)?;
                    part = &part[n..];
                }
                buf.fill(0);
                if wish.borrow().len == 0 {
                    tls.said().await.map_err(|_| Problem::Network)?;
                }
            }
            Next::Hear => match tls.hear(&mut buf).await {
                Ok(0) | Err(()) => return Ok(()),
                Ok(n) => hand_over(&buf[..n], pipe).await,
            },
        }
    }
}
