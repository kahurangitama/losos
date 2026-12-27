//! One installation: fetch the package next to the other apps, check it, put it in place of the old one.

use crate::{hasher, Entry, Line, List, Source};
use ed25519_dalek::{Signature, VerifyingKey};
use sc_abi::{crc32, meta_size, Header, Kind, Meta, Version, FLAG_SIGNED, HEADER_SIZE, META_MAX, SIGN_SIZE, STR_MAX};
use sc_hal::{Http, HttpProblem, Platform, Storage};
use sha2::{Digest, Sha256};

const DIRS: [&str; 2] = ["/apps", "/ext"];
/// Where a package of this kind belongs.
fn dir(kind: Kind) -> &'static str {
    DIRS[kind.is_extension() as usize]
}
/// Unfinished downloads. The app manager looks only at `.cvr`.
const PART: &str = ".PRT";
/// Bytes gathered before they go to the card.
const CHUNK: usize = 4096;
/// The card rounds a file up to a whole cluster.
const CLUSTER_KIB: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    NoRoom,
    Network,
    /// The server's certificate does not fit the date of the phone.
    Date,
    /// The server could not prove who it is.
    Untrusted,
    Card,
    /// Not the app of the list, or not signed by us.
    Damaged,
}

impl From<HttpProblem> for Problem {
    fn from(p: HttpProblem) -> Self {
        match p {
            HttpProblem::Date => Problem::Date,
            HttpProblem::Untrusted => Problem::Untrusted,
            HttpProblem::Network | HttpProblem::Answer(_) | HttpProblem::Address | HttpProblem::Moved => Problem::Network,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Bytes of the package on the card or in memory.
    Loading(u32),
    Checking,
    Done,
    Failed(Problem),
}

enum State {
    Start,
    Loading,
    Checking { at: u32, end: u32, hash: Sha256 },
    Over(Step),
}

pub struct Job {
    id: Line<STR_MAX>,
    version: Version,
    size: u32,
    permissions: u32,
    kind: Kind,
    source: Source,
    part: Line<20>,
    /// The file of the installed version.
    old: Option<Line<48>>,
    state: State,
    /// Bytes on the card, and after them in `buf`.
    saved: u32,
    buf: [u8; CHUNK],
    held: usize,
}

/// Unfinished download of `e`: a name that says which app, version and size it is.
fn part_name(e: &Entry) -> Line<20> {
    let crc = [e.version.0, e.size].iter().fold(crc32(0, e.id.as_bytes()), |crc, n| crc32(crc, &n.to_le_bytes()));
    Line::new(format_args!("{}/{crc:08X}{PART}", dir(e.kind)))
}

fn size_of<S: Storage>(st: &mut S, path: &str) -> Option<u32> {
    let (dir, name) = path.rsplit_once('/')?;
    let mut size = None;
    let _ = st.list(dir, &mut |n, s| {
        if n.eq_ignore_ascii_case(name) {
            size = Some(s);
        }
    });
    size
}

/// Remove unfinished downloads that the list no longer has.
pub fn clean<S: Storage>(st: &mut S, list: &List) {
    // a listing cannot remove files: one per round
    for d in DIRS.into_iter().flat_map(|d| [d; 32]) {
        let mut found: Option<Line<20>> = None;
        let _ = st.list(d, &mut |n, _| {
            let ours = n.len() == 12 && n.is_ascii() && n[8..].eq_ignore_ascii_case(PART);
            if ours && found.is_none() && !list.iter().any(|e| part_name(&e).strip_prefix(d).is_some_and(|p| p[1..].eq_ignore_ascii_case(n))) {
                found = Some(Line::new(format_args!("{d}/{n}")));
            }
        });
        if let Some(f) = found {
            let _ = st.remove(&f);
        }
    }
}

/// The signature `sig` of a package with this hash is made with one of the keys.
pub fn verify(keys: &[[u8; 32]], hash: &[u8], sig: &[u8; SIGN_SIZE]) -> bool {
    let sig = Signature::from_bytes(sig);
    keys.iter().filter_map(|k| VerifyingKey::from_bytes(k).ok()).any(|k| k.verify_strict(hash, &sig).is_ok())
}

impl Job {
    /// `old` is the path of the installed version. Nothing happens before the first `step`.
    pub fn new(e: &Entry, old: Option<&str>, source: Source) -> Self {
        Self {
            id: Line::new(format_args!("{}", e.id)),
            version: e.version,
            size: e.size,
            permissions: e.permissions,
            kind: e.kind,
            source,
            part: part_name(e),
            old: old.map(|o| Line::new(format_args!("{o}"))),
            state: State::Start,
            saved: 0,
            buf: [0; CHUNK],
            held: 0,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn size(&self) -> u32 {
        self.size
    }

    /// Do a little; call it until it says `Done` or `Failed`. What was fetched stays on the card for the next `Job`,
    /// unless it turned out to be damaged.
    pub fn step<S: Storage, P: Platform>(&mut self, st: &mut S, net: &mut P) -> Step {
        let r = match &mut self.state {
            State::Start => self.start(st, net),
            State::Loading => self.load(st, net),
            State::Checking { .. } => self.check(st),
            State::Over(s) => return *s,
        };
        let step = r.unwrap_or_else(|p| {
            self.stop(st, net);
            if p == Problem::Damaged {
                let _ = st.remove(&self.part);
            }
            Step::Failed(p)
        });
        if matches!(step, Step::Done | Step::Failed(_)) {
            self.state = State::Over(step);
        }
        step
    }

    /// Break off; the next `Job` for this app goes on from here.
    pub fn stop<S: Storage, P: Platform>(&mut self, st: &mut S, net: &mut P) {
        if matches!(self.state, State::Loading) {
            net.http_stop();
            let _ = self.save(st);
        }
        self.state = State::Over(Step::Failed(Problem::Network));
    }

    fn start<S: Storage, P: Platform>(&mut self, st: &mut S, net: &mut P) -> Result<Step, Problem> {
        self.saved = size_of(st, &self.part).unwrap_or(0);
        if self.saved > self.size {
            st.remove(&self.part).map_err(|_| Problem::Card)?;
            self.saved = 0;
        }
        if self.saved == self.size {
            return self.loaded(st);
        }
        if let Some((_, Some(free))) = st.space(dir(self.kind)) {
            if free < (self.size - self.saved).div_ceil(1024) + CLUSTER_KIB {
                return Err(Problem::NoRoom);
            }
        }
        let url: Line<200> = Line::new(format_args!("{}apps/{}-{}.cvr", self.source.url, &*self.id, self.version));
        if !net.http_get(&url, self.saved) {
            return Err(Problem::Network);
        }
        self.state = State::Loading;
        Ok(Step::Loading(self.saved))
    }

    fn load<S: Storage, P: Platform>(&mut self, st: &mut S, net: &mut P) -> Result<Step, Problem> {
        match net.http_poll(&mut self.buf[self.held..]) {
            Http::Waiting => {}
            Http::Data(n) => {
                self.held += n;
                if self.saved + self.held as u32 > self.size {
                    self.held = 0;
                    return Err(Problem::Damaged);
                }
                if self.held == CHUNK {
                    self.save(st)?;
                }
            }
            Http::End => {
                self.save(st)?;
                if self.saved != self.size {
                    return Err(Problem::Damaged);
                }
                return self.loaded(st);
            }
            Http::Failed(p) => return Err(p.into()),
        }
        Ok(Step::Loading(self.saved + self.held as u32))
    }

    fn save<S: Storage>(&mut self, st: &mut S) -> Result<(), Problem> {
        let data = &self.buf[..core::mem::take(&mut self.held)];
        if data.is_empty() {
            return Ok(());
        }
        let done = if self.saved > 0 {
            st.append(&self.part, data)
        } else {
            let _ = st.mkdir(dir(self.kind));
            st.write_file(&self.part, data)
        };
        done.map_err(|_| Problem::Card)?;
        self.saved += data.len() as u32;
        Ok(())
    }

    /// The whole file is on the card: is it what the list promised?
    fn loaded<S: Storage>(&mut self, st: &mut S) -> Result<Step, Problem> {
        let mut read = |at: u32, b: &mut [u8]| st.read(&self.part, at, b).map_err(|_| Problem::Card).and_then(|n| if n == b.len() { Ok(()) } else { Err(Problem::Damaged) });
        let mut hb = [0; HEADER_SIZE];
        read(0, &mut hb)?;
        let hdr = Header::parse(&hb, self.size).map_err(|_| Problem::Damaged)?;
        let mut mb = [0; META_MAX];
        read(HEADER_SIZE as u32, &mut mb[..2])?;
        let msize = meta_size([mb[0], mb[1]]).map_err(|_| Problem::Damaged)?;
        let mb = &mut mb[..msize as usize];
        read(HEADER_SIZE as u32, mb)?;
        let m = Meta::parse(mb).map_err(|_| Problem::Damaged)?;
        let same = m.id == &*self.id && m.version == self.version && m.permissions == self.permissions && m.kind == self.kind;
        if !same || hdr.flags & FLAG_SIGNED == 0 || hdr.layout(msize, |o, b| read(o, b).is_ok()).is_err() {
            return Err(Problem::Damaged);
        }
        self.state = State::Checking { at: 0, end: hdr.content_end(), hash: hasher() };
        Ok(Step::Checking)
    }

    fn check<S: Storage>(&mut self, st: &mut S) -> Result<Step, Problem> {
        let State::Checking { at, end, hash } = &mut self.state else { return Err(Problem::Damaged) };
        let mut read = |at, b: &mut [u8]| (st.read(&self.part, at, b) == Ok(b.len())).then_some(()).ok_or(Problem::Card);
        if at < end {
            let b = &mut self.buf[..CHUNK.min((*end - *at) as usize)];
            read(*at, b)?;
            hash.update(&b);
            *at += b.len() as u32;
            return Ok(Step::Checking);
        }
        let mut sig = [0; SIGN_SIZE];
        read(*end, &mut sig)?;
        if !verify(self.source.keys, &hash.clone().finalize(), &sig) {
            return Err(Problem::Damaged);
        }
        self.replace(st).map_err(|_| Problem::Card)?;
        Ok(Step::Done)
    }

    /// Whenever the power goes, the old version, the new one or the whole download is left.
    fn replace<S: Storage>(&mut self, st: &mut S) -> Result<(), sc_hal::Error> {
        // the phone creates only short names: the end of the id, or the name of the download if that is taken
        let (old, dir) = (self.old.as_deref(), dir(self.kind));
        let mut target: Line<20> = Line::new(format_args!("{dir}/{:.8}.cvr", self.id.rsplit('.').next().unwrap_or("")));
        if !old.is_some_and(|o| o.eq_ignore_ascii_case(&target)) && size_of(st, &target).is_some() {
            target = Line::new(format_args!("{}.cvr", &self.part[..self.part.len() - PART.len()]));
        }
        if size_of(st, &target).is_some() {
            st.remove(&target)?;
        }
        st.rename(&self.part, &target[dir.len() + 1..])?;
        if let Some(o) = old.filter(|o| !o.eq_ignore_ascii_case(&target)) {
            // the app manager takes the newer one of two
            let _ = st.remove(o);
        }
        Ok(())
    }
}
