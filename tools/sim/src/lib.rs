//! Host "device". Implements the HAL on std so the whole OS stack (kernel, appmgr, UI, apps)
//! can run and be tested without hardware. Apps are native fns selected by `FLAG_SIM_NATIVE`.
use sc_abi::{key, Header, SysApi};
use sc_hal::{Display, Error, KeyEvent, Keypad, Platform, Storage};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

pub const W: u16 = 240;
pub const H: u16 = 320;
const MIN_KHZ: u32 = 87_500;

/// Table of host-native apps; `.cvr` entry_offset indexes into it.
pub static NATIVE_APPS: &[extern "C" fn(*const SysApi) -> i32] = &[app_keys::app_main, tone_app, app_radio::app_main, app_files::app_main, mic_app, app_recorder::app_main, app_video::app_main, app_camera::app_main, media_app, app_browser::app_main, language_app, synth_app, app_mail::app_main, app_ember::app_main];

/// Test app: a tune over and over with a short one over it, a second long; then the tune alone.
extern "C" fn synth_app(api: *const SysApi) -> i32 {
    use sc_sdk::synth::{Synth, MUSIC};
    let Some(sys) = (unsafe { sc_sdk::Sys::from_raw(api) }) else { return -1 };
    let mut synth = match Synth::open(sys, 16_000) {
        Ok(s) => s,
        Err(e) => {
            sys.log(&format!("synth {e}"));
            return 0;
        }
    };
    let tune = include_bytes!("../../../ext/synth/engine/tests/demo.mid");
    sys.log(&format!("tune {:?} {:?}", synth.music(tune, true), synth.effect(&tune[..50])));
    let end = sys.millis() + 6000;
    while sys.millis() < end {
        sys.poll_event(20);
        synth.pump();
    }
    sys.log(&format!("at {:?}", synth.position(MUSIC)));
    synth.stop(MUSIC);
    while synth.pump() {
        sys.poll_event(20);
    }
    sys.log("silence");
    0
}

/// Test app: logs the language it was told to speak.
extern "C" fn language_app(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { sc_sdk::Sys::from_raw(api) }) else { return -1 };
    sys.log(&format!("speak {}", String::from_utf8_lossy(&sys.language()).trim_end_matches('\0')));
    0
}

/// Test app: logs the buttons of the headphones until End.
extern "C" fn media_app(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { sc_sdk::Sys::from_raw(api) }) else { return -1 };
    while let Some(e) = sys.poll_event(u32::MAX) {
        match e.kind {
            sc_sdk::EV_QUIT => break,
            sc_sdk::EV_MEDIA => sys.log(&format!("button {}", e.key)),
            _ => {}
        }
    }
    0
}

/// Test app: plays one second of a 500 Hz square wave at 8 kHz through the System API and returns WITHOUT
/// closing audio (the OS must do that).
extern "C" fn tone_app(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { sc_sdk::Sys::from_raw(api) }) else { return -1 };
    if !sys.audio_open(8000) {
        return 1;
    }
    let wave: Vec<i16> = (0..8000).map(|i| if (i / 8) % 2 == 0 { 8000 } else { -8000 }).collect();
    let mut sent = 0;
    while sent < wave.len() {
        let n = sys.audio_write(&wave[sent..]);
        sent += n;
        if n == 0 {
            sys.poll_event(20); // let time pass: the backend drains while we wait
        }
    }
    while sys.audio_space() < AUDIO_QUEUE {
        sys.poll_event(4); // let the queue drain
    }
    0
}

/// Test app: records 0.2 s into a file, corrects its first bytes and gives it a long name. Leaves the microphone on.
extern "C" fn mic_app(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { sc_sdk::Sys::from_raw(api) }) else { return -1 };
    if !sys.mic_open(16_000, 128) {
        return 1;
    }
    let (mut pcm, mut n) = ([0i16; 1024], 0);
    while n < 3200 {
        let new = sys.mic_read(&mut pcm).unwrap();
        let bytes: Vec<u8> = pcm[..new].iter().flat_map(|x| x.to_le_bytes()).collect();
        assert!(new == 0 || sys.append_file("/REC.BIN", &bytes));
        n += new;
        sys.poll_event(20);
    }
    assert!(sys.patch_file("/REC.BIN", 0, b"head") && sys.rename_file("/REC.BIN", "Моя нотатка.bin"));
    assert!(sys.card_space().is_some());
    0
}

/// What the simulated speaker received.
#[derive(Default)]
pub struct AudioState {
    /// The highest volume at which sound was given.
    pub loudest: u8,
    pub open: bool,
    pub rate: u32,
    pub volume: u8,
    pub opens: u32,
    pub closes: u32,
    pub queue: std::collections::VecDeque<i16>,
    /// Everything that was drained to the "DAC" while open.
    pub played: Vec<i16>,
    /// Drain ticks that found the queue empty while open.
    pub underruns: u32,
}
pub const AUDIO_QUEUE: usize = 4096;

pub struct Shared {
    pub fb: Vec<u16>,
    pub script: Vec<Step>,
    pub snapshots: Vec<Vec<u16>>,
    pub finished: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Key(u16),
    /// Press or release, for keys that are held.
    Hold(u16, bool),
    Snap,
    /// A button of the headphones, `key::MEDIA_*`.
    Media(u16),
    /// `n` keypad polls that return nothing (lets virtual time pass without finishing the script).
    Wait(u32),
}

pub type Handle = Rc<RefCell<Shared>>;

pub fn new_shared(script: Vec<Step>) -> Handle {
    Rc::new(RefCell::new(Shared { fb: vec![0; W as usize * H as usize], script, snapshots: vec![], finished: false }))
}

pub fn parse_script(s: &str) -> Result<Vec<Step>, String> {
    s.split(',').filter(|t| !t.is_empty()).map(|t| {
        Ok(match t {
            "snap" => Step::Snap,
            // press4 ... release4: a held key
            w if w.starts_with("press") || w.starts_with("release") => match (parse_script(w.trim_start_matches("press").trim_start_matches("release"))?.pop(), w.starts_with("press")) {
                (Some(Step::Key(k)), down) => Step::Hold(k, down),
                _ => return Err(format!("bad key in '{t}'")),
            },
            w if w.starts_with("wait") => Step::Wait(w[4..].parse().map_err(|_| format!("bad wait '{t}'"))?),
            "next" => Step::Media(key::MEDIA_NEXT),
            "up" => Step::Key(key::UP),
            "down" => Step::Key(key::DOWN),
            "left" => Step::Key(key::LEFT),
            "right" => Step::Key(key::RIGHT),
            "ok" => Step::Key(key::OK),
            "call" => Step::Key(key::CALL),
            "end" => Step::Key(key::END),
            "softl" => Step::Key(key::SOFT_L),
            "softr" => Step::Key(key::SOFT_R),
            "star" => Step::Key(key::STAR),
            "pound" => Step::Key(key::POUND),
            d if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() => Step::Key(key::DIGIT0 + (d.as_bytes()[0] - b'0') as u16),
            _ => return Err(format!("unknown key '{t}'")),
        })
    }).collect()
}

pub struct SimDisplay { pub sh: Handle, win: (u16, u16, u16, u16), cur: (u16, u16) }
impl SimDisplay {
    pub fn new(sh: Handle) -> Self { Self { sh, win: (0, 0, W - 1, H - 1), cur: (0, 0) } }
}
impl Display for SimDisplay {
    fn width(&self) -> u16 { W }
    fn height(&self) -> u16 { H }
    fn set_window(&mut self, x0: u16, y0: u16, x1: u16, y1: u16) {
        assert!(x0 <= x1 && y0 <= y1 && x1 < W && y1 < H, "window out of range");
        self.win = (x0, y0, x1, y1);
        self.cur = (x0, y0);
    }
    fn write_pixels(&mut self, px: &[u16]) {
        let mut sh = self.sh.borrow_mut();
        for &p in px {
            sh.fb[self.cur.1 as usize * W as usize + self.cur.0 as usize] = p;
            self.cur.0 += 1;
            if self.cur.0 > self.win.2 { self.cur = (self.win.0, self.cur.1 + 1); }
            if self.cur.1 > self.win.3 { self.cur = (self.win.0, self.win.1); }
        }
    }
    fn set_backlight(&mut self, _: u8) {}
    fn direct(&mut self, x: u16, y: u16, w: u16, h: u16) -> Option<(*mut u16, usize)> {
        assert!(x + w <= W && y + h <= H);
        Some((self.sh.borrow_mut().fb[y as usize * W as usize + x as usize..].as_mut_ptr(), W as usize))
    }
}

pub struct SimKeypad { pub sh: Handle, held: Option<u16> }
impl SimKeypad { pub fn new(sh: Handle) -> Self { Self { sh, held: None } } }
impl Keypad for SimKeypad {
    fn poll(&mut self) -> Option<KeyEvent> {
        if let Some(k) = self.held.take() { return Some(KeyEvent { key: k, pressed: false }); }
        let mut sh = self.sh.borrow_mut();
        loop {
            if sh.script.is_empty() { sh.finished = true; return None; }
            match sh.script.remove(0) {
                Step::Snap => { let f = sh.fb.clone(); sh.snapshots.push(f); }
                Step::Wait(n) => { if n > 1 { sh.script.insert(0, Step::Wait(n - 1)); } return None; }
                Step::Media(k) => { sh.script.insert(0, Step::Media(k)); return None; }
                Step::Hold(key, pressed) => return Some(KeyEvent { key, pressed }),
                Step::Key(k) => { self.held = Some(k); return Some(KeyEvent { key: k, pressed: true }); }
            }
        }
    }
}

pub struct SimStorage(pub PathBuf);
impl SimStorage {
    fn resolve(&self, p: &str) -> PathBuf { self.0.join(p.trim_start_matches('/')) }
}
impl Storage for SimStorage {
    fn list(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        let rd = std::fs::read_dir(self.resolve(dir)).map_err(|_| Error::NotFound)?;
        for e in rd.flatten() {
            let md = e.metadata().map_err(|_| Error::Io)?;
            if md.is_file() { if let Some(n) = e.file_name().to_str() { f(n, md.len() as u32); } }
        }
        Ok(())
    }
    fn list_marked(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, u32)) -> Result<(), Error> {
        let dir = self.resolve(dir);
        SimStorage(dir.clone()).list("/", &mut |n, size| {
            let at = std::fs::metadata(dir.join(n)).and_then(|m| m.modified()).unwrap();
            f(n, size, at.duration_since(std::time::UNIX_EPOCH).unwrap().as_micros() as u32)
        })
    }
    fn list_ex(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, bool)) -> Result<(), Error> {
        let mut all: Vec<_> = std::fs::read_dir(self.resolve(dir)).map_err(|_| Error::NotFound)?.flatten().collect();
        all.sort_by_key(|e| e.file_name());
        for e in all {
            let md = e.metadata().map_err(|_| Error::Io)?;
            if let Some(n) = e.file_name().to_str() { f(n, if md.is_dir() { 0 } else { md.len() as u32 }, md.is_dir()); }
        }
        Ok(())
    }
    fn read(&mut self, path: &str, offset: u32, buf: &mut [u8]) -> Result<usize, Error> {
        use std::io::{Read, Seek, SeekFrom};
        let mut f = std::fs::File::open(self.resolve(path)).map_err(|_| Error::NotFound)?;
        f.seek(SeekFrom::Start(offset as u64)).map_err(|_| Error::Io)?;
        let mut n = 0;
        while n < buf.len() {
            match f.read(&mut buf[n..]).map_err(|_| Error::Io)? { 0 => break, k => n += k }
        }
        Ok(n)
    }
    fn append(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        use std::io::Write;
        let f = std::fs::OpenOptions::new().append(true).create(true).open(self.resolve(path));
        f.and_then(|mut f| f.write_all(data)).map_err(|_| Error::Io)
    }
    fn patch(&mut self, path: &str, offset: u32, data: &[u8]) -> Result<(), Error> {
        let mut all = std::fs::read(self.resolve(path)).map_err(|_| Error::NotFound)?;
        all.get_mut(offset as usize..offset as usize + data.len()).ok_or(Error::TooLarge)?.copy_from_slice(data);
        std::fs::write(self.resolve(path), all).map_err(|_| Error::Io)
    }
    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        // the driver on the phone creates only short names
        let name = path.rsplit('/').next().unwrap();
        let (stem, ext) = name.split_once('.').unwrap_or((name, ""));
        if !self.resolve(path).exists() && (!path.is_ascii() || stem.len() > 8 || ext.len() > 3) { return Err(Error::Unsupported); }
        std::fs::write(self.resolve(path), data).map_err(|_| Error::Io)
    }
    fn write_file_parts(&mut self, path: &str, head: &[u8], data: &[u8]) -> Result<(), Error> { self.write_file(path, &[head, data].concat()) }
    fn mkdir(&mut self, path: &str) -> Result<(), Error> { std::fs::create_dir(self.resolve(path)).map_err(|_| Error::Io) }
    fn remove(&mut self, path: &str) -> Result<(), Error> {
        let p = self.resolve(path);
        if p.is_dir() { std::fs::remove_dir(p) } else { std::fs::remove_file(p) }.map_err(|_| Error::NotFound)
    }
    fn rename(&mut self, path: &str, name: &str) -> Result<(), Error> {
        let (from, to) = (self.resolve(path), self.resolve(path).with_file_name(name));
        if to.exists() { return Err(Error::Unsupported); }
        std::fs::rename(from, to).map_err(|_| Error::NotFound)
    }
    fn relocate(&mut self, path: &str, to: &str) -> Result<(), Error> {
        let (from, to) = (self.resolve(path), self.resolve(to));
        if to.exists() || !from.is_file() { return Err(Error::Unsupported); }
        std::fs::rename(from, to).map_err(|_| Error::NotFound)
    }
    fn space(&mut self, _: &str) -> Option<(u32, Option<u32>)> { Some((7_600_000, Some(2_516_582))) }
}

/// What the simulated receiver hears, in kHz.
pub const RADIO_STATIONS: [u32; 7] = [88_400, 91_200, 95_100, 98_000, 101_500, 103_600, 104_800];

/// Virtual clock: `idle` advances time instantly. Exits the idle loop of the OS once the
/// key script is exhausted (there is nothing left that could wake the system).
pub struct SimPlatform { pub sh: Handle, pub now: u32, pub log: Rc<RefCell<Vec<String>>>, pub audio: Rc<RefCell<AudioState>>, pub radio: Option<(u32, bool, u32)>, pub radio_volume: u8, pub bt: SimBt, pub mic: Option<(u32, u32, u32)>, pub rings: std::ops::Range<u32>, pub blind: bool, pub offer: SimOffer, pub ussd: Option<SimUssd>, pub http: Option<SimHttp>, pub page: Option<SimPage>, pub talk: Option<SimTalk>, pub web: PathBuf, locked_sim: Option<sc_hal::dsp::Net> }

/// A download over plain HTTP from this computer, and the bytes still to come.
pub struct SimHttp { stream: std::io::BufReader<std::net::TcpStream>, left: usize }
impl SimHttp {
    fn get(url: &str, from: u32) -> Option<Self> {
        use std::io::{BufRead, Write};
        let (host, path) = url.strip_prefix("http://")?.split_once('/')?;
        let addr: std::net::SocketAddr = host.parse().ok()?;
        assert!(addr.ip().is_loopback(), "the simulator fetches only from this computer");
        let mut stream = std::net::TcpStream::connect(addr).ok()?;
        stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).ok()?;
        write!(stream, "GET /{path} HTTP/1.1\r\nHost: {host}\r\nRange: bytes={from}-\r\nConnection: close\r\n\r\n").ok()?;
        let mut stream = std::io::BufReader::new(stream);
        let mut lines = vec![];
        loop {
            let mut line = String::new();
            stream.read_line(&mut line).ok().filter(|&n| n > 0)?;
            if line.trim().is_empty() { break; }
            lines.push(line.trim().to_ascii_lowercase());
        }
        let status = lines.first()?.split(' ').nth(1)?.to_string();
        let left = lines.iter().find_map(|l| l.strip_prefix("content-length:"))?.trim().parse().ok()?;
        (status == "206" || status == "200" && from == 0).then_some(Self { stream, left })
    }
}

/// Web pages for apps. With `SIM_WEB` set in the environment they come from the real sites, through the phone's own HTTPS code; otherwise from
/// files next to the card, see `web_of`: `<host>/<path, / as _>`. One that begins with `MOVED ` sends the browser on.
pub enum SimPage { File(Vec<u8>, usize), Web(sc_https::Download<'static>), Failed(sc_hal::HttpProblem) }
struct Socket(std::net::TcpStream);
impl sc_https::Link for Socket {
    fn recv(&mut self, to: &mut [u8]) -> Option<usize> { wait(std::io::Read::read(&mut self.0, to)) }
    fn send(&mut self, data: &[u8]) -> Option<usize> { wait(std::io::Write::write(&mut self.0, data)) }
}
fn wait(r: std::io::Result<usize>) -> Option<usize> {
    match r { Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => None, r => Some(r.unwrap_or(0)) }
}
impl SimPage {
    fn get(web: &std::path::Path, url: &str, want: sc_hal::Want) -> Self {
        use sc_hal::HttpProblem as Problem;
        let Some((host, path, port)) = sc_https::page_parts(url) else { return Self::Failed(Problem::Address) };
        if std::env::var_os("SIM_WEB").is_none() {
            return match std::fs::read(web.join(host).join(path.replace('/', "_"))) {
                Ok(data) => Self::File(data, 0),
                Err(_) if web.join(host).exists() => Self::Failed(Problem::Answer(404)),
                Err(_) => Self::Failed(Problem::Network),
            };
        }
        let Ok(stream) = std::net::TcpStream::connect((host, port)) else { return Self::Failed(Problem::Network) };
        stream.set_nonblocking(true).unwrap();
        let mut seed = [0; 32];
        std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom").unwrap(), &mut seed).unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        // a few pages in a run: they may stay
        let (memory, url) = (Box::leak(Box::new(sc_https::Memory::new())), Box::leak(url.to_owned().into_boxed_str()));
        sc_https::Download::page_over(memory, Socket(stream), url, want, now, seed).map_or_else(Self::Failed, Self::Web)
    }
    fn poll(&mut self, buf: &mut [u8]) -> sc_hal::Http {
        use sc_hal::{Http, HttpProblem as Problem};
        match self {
            Self::Failed(p) => Http::Failed(*p),
            Self::Web(d) => {
                let r = d.poll(buf);
                if r == Http::Waiting { std::thread::sleep(std::time::Duration::from_millis(5)); }
                r
            }
            Self::File(data, at) => {
                let moved = data.starts_with(b"MOVED ");
                if moved && *at == 0 { *at = 6; }
                let n = (data.len() - *at).min(1024).min(buf.len());
                if n == 0 { return if moved { Http::Failed(Problem::Moved) } else { Http::End }; }
                buf[..n].copy_from_slice(&data[*at..*at + n]);
                *at += n;
                Http::Data(n)
            }
        }
    }
}

/// A network that knows the code `*111#`: when something was last sent to it, the changes before that, and what comes 2 s later.
#[derive(Default)]
pub struct SimUssd { at: u32, turn: u8, next: sc_hal::dsp::UssdState, text: String }
impl SimUssd {
    fn now(&self, now: u32) -> sc_hal::dsp::Ussd {
        use sc_hal::dsp::{Ussd, UssdState};
        match self.next {
            UssdState::None => Ussd { state: UssdState::None, turn: self.turn },
            _ if now < self.at + 2000 => Ussd { state: UssdState::Asking, turn: self.turn },
            next => Ussd { state: next, turn: self.turn + 1 },
        }
    }
}

/// A file of `size` ones from the paired device: when it is offered, the bytes given so far once it was accepted.
#[derive(Default)]
pub struct SimOffer { at: u32, size: usize, given: Option<usize>, part: Vec<u8> }

/// A paired device that takes files: size and bytes so far of the one being sent.
#[derive(Default)]
pub struct SimBt { size: usize, data: Vec<u8>, part: Vec<u8> }
#[derive(Debug)]
pub struct ScriptDone;

impl Platform for SimPlatform {
    fn http_get(&mut self, url: &str, from: u32) -> bool {
        self.http = SimHttp::get(url, from);
        if let Some(h) = &self.http { let _ = h.stream.get_ref().set_read_timeout(Some(std::time::Duration::from_millis(20))); }
        self.http.is_some()
    }
    /// At most 1 KB at a time, so that a download takes a while in simulated time.
    fn http_poll(&mut self, buf: &mut [u8]) -> sc_hal::Http {
        use std::io::Read;
        if let Some(p) = &mut self.page { return p.poll(buf); }
        let Some(h) = &mut self.http else { return sc_hal::Http::Failed(sc_hal::HttpProblem::Network) };
        if h.left == 0 { self.http = None; return sc_hal::Http::End; }
        let n = buf.len().min(1024).min(h.left);
        match h.stream.read(&mut buf[..n]) {
            Ok(n) if n > 0 => { h.left -= n; sc_hal::Http::Data(n) }
            // the server takes its time
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => sc_hal::Http::Waiting,
            _ => { self.http = None; sc_hal::Http::Failed(sc_hal::HttpProblem::Network) }
        }
    }
    fn http_page(&mut self, url: &str, want: sc_hal::Want) -> bool {
        self.page = Some(SimPage::get(&self.web, url, want));
        true
    }
    fn http_stop(&mut self) { (self.http, self.page, self.talk) = (None, None, None); }
    fn secure_open(&mut self, host: &str, port: u16) -> bool {
        self.http_stop();
        self.log.borrow_mut().push(format!("secure {host} {port}"));
        let seed = std::array::from_fn(|i| i as u8 ^ port as u8);
        self.talk = if std::env::var_os("SIM_WEB").is_some() {
            let Ok(s) = std::net::TcpStream::connect((host, port)) else { return false };
            s.set_nonblocking(true).unwrap();
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
            let (memory, host) = (Box::leak(Box::new(sc_https::Memory::new())), Box::leak(host.to_owned().into_boxed_str()));
            sc_https::Stream::start(memory, Socket(s), host, now, seed).ok().map(SimTalk::Real)
        } else {
            let to = MAIL.get().map(|m| if port == 993 { m.0 } else { m.1 });
            to.and_then(|p| std::net::TcpStream::connect(("127.0.0.1", p)).ok()).map(SimTalk::Plain)
        };
        self.talk.is_some()
    }
    fn secure_send(&mut self, data: &[u8]) -> usize {
        match &mut self.talk {
            Some(SimTalk::Real(s)) => s.send(data),
            // as on the phone: not all at once
            Some(SimTalk::Plain(s)) => std::io::Write::write(s, &data[..data.len().min(700)]).unwrap_or(0),
            None => 0,
        }
    }
    fn secure_recv(&mut self, buf: &mut [u8]) -> sc_hal::Http {
        use sc_hal::{Http, HttpProblem};
        let r = match &mut self.talk {
            Some(SimTalk::Real(s)) => s.recv(buf),
            Some(SimTalk::Plain(s)) => {
                let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(20)));
                let n = buf.len().min(512);
                match std::io::Read::read(s, &mut buf[..n]) {
                    Ok(0) => Http::End,
                    Ok(n) => Http::Data(n),
                    Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Http::Waiting,
                    Err(_) => Http::Failed(HttpProblem::Network),
                }
            }
            None => Http::Failed(HttpProblem::Network),
        };
        if r == Http::Waiting && matches!(self.talk, Some(SimTalk::Real(_))) { std::thread::sleep(std::time::Duration::from_millis(5)); }
        if matches!(r, Http::End | Http::Failed(_)) { self.talk = None; }
        r
    }
    fn new_key(&mut self) -> Option<[u8; 32]> { Some([7; 32]) }
    fn seal(&mut self, key: &[u8; 32], whose: &[u8], data: &mut [u8], len: usize) -> Option<usize> { sc_https::seal(key, [self.now as u8; 12], whose, data, len) }
    fn unseal(&mut self, key: &[u8; 32], whose: &[u8], data: &mut [u8], len: usize) -> Option<usize> { sc_https::open(key, whose, data, len) }
    fn millis(&self) -> u32 { self.now }
    fn camera_open(&mut self) -> Option<sc_hal::camera::CameraInfo> {
        self.blind.then_some(sc_hal::camera::CameraInfo { width: 240, height: 320, name: *b"blind\0\0\0\0\0\0\0", flash: false })
    }
    fn camera_frame(&mut self, _: &mut [u16], _: usize, _: usize) -> i32 {
        if !self.blind { return -1; }
        self.now += 500;
        assert!(self.now < 600_000, "nobody can leave the camera");
        0
    }
    fn gsm_on(&mut self, _: u8, pin: &str) -> bool {
        use sc_hal::{dsp::NetState, sim::SimState};
        let Some(net) = self.locked_sim.as_mut() else { return false };
        (net.state, net.card) = match pin {
            "" => (NetState::NoCard, SimState::PinNeeded),
            "0123" => (NetState::Home, SimState::Ready),
            _ => (NetState::NoCard, SimState::PinWrong),
        };
        self.log.borrow_mut().push(format!("sim {:?}", net.card));
        true
    }
    fn gsm_net(&self) -> sc_hal::dsp::Net {
        use sc_hal::dsp::{CallState, Net, PhoneCall};
        let mut net = self.locked_sim.unwrap_or_else(Net::default);
        if !self.rings.is_empty() && self.now >= self.rings.start {
            let state = if self.now < self.rings.end { CallState::Incoming } else { CallState::Over };
            net.call = PhoneCall { state, incoming: true, len: 3, ..Default::default() };
            net.call.number[..3].copy_from_slice(b"555");
        }
        if let Some(u) = &self.ussd {
            net.state = sc_hal::dsp::NetState::Home;
            net.ussd = u.now(self.now);
        }
        net
    }
    fn gsm_ussd(&mut self, text: &str) -> bool {
        use sc_hal::dsp::UssdState;
        let now = self.now;
        let Some(u) = &mut self.ussd else { return false };
        let before = u.now(now);
        self.log.borrow_mut().push(format!("ussd {text}"));
        let (next, says) = match (before.state, text) {
            (UssdState::Asking, _) => return false,
            (UssdState::Menu, "1") => (UssdState::Done, "Тариф діє до 31.12\nЗалишок: 0,00 грн\n100 хвилин\n50 SMS\n500 МБ\n".repeat(4)),
            (UssdState::Menu, _) => (UssdState::Refused(36), String::new()),
            (_, "*111#") => (UssdState::Menu, "Мої послуги\n1 Залишок\n2 Тариф\n0 Вихід".into()),
            (_, "*112#") => (UssdState::Silent, String::new()),
            _ => (UssdState::Refused(18), String::new()),
        };
        *u = SimUssd { at: now, turn: before.turn + 1, next, text: says };
        true
    }
    fn gsm_ussd_stop(&mut self) {
        let now = self.now;
        self.log.borrow_mut().push("ussd stop".into());
        if let Some(u) = &mut self.ussd {
            *u = SimUssd { turn: u.now(now).turn + 1, ..Default::default() };
        }
    }
    fn gsm_ussd_text(&self, out: &mut [u8; sc_hal::dsp::Ussd::TEXT]) -> usize {
        let Some(u) = self.ussd.as_ref().filter(|u| u.now(self.now).state == u.next) else { return 0 };
        // whole letters only
        let n = u.text.char_indices().map(|(i, c)| i + c.len_utf8()).take_while(|n| *n <= out.len()).last().unwrap_or(0);
        out[..n].copy_from_slice(&u.text.as_bytes()[..n]);
        n
    }
    fn idle(&mut self, ms: u32) {
        self.now = self.now.wrapping_add(ms);
        {
            // The simulated DAC consumes rate * ms / 1000 samples (carry-free: ms is small and rates are round).
            let mut a = self.audio.borrow_mut();
            if a.open {
                let n = (a.rate as u64 * ms as u64 / 1000) as usize;
                for _ in 0..n {
                    match a.queue.pop_front() {
                        Some(s) => a.played.push(s),
                        None => {
                            a.underruns += 1;
                            break;
                        }
                    }
                }
            }
        }
        if self.sh.borrow().finished {
            std::panic::resume_unwind(Box::new(ScriptDone)); // no panic hook involved
        }
    }
    fn log(&mut self, msg: &str) { self.log.borrow_mut().push(msg.to_string()); }
    // `mic`: rate, when it began, samples taken. It hears a 250 Hz square wave that swells and fades.
    fn mic_open(&mut self, rate: u32, _: u8) -> bool {
        self.audio_close();
        self.mic = Some((rate, self.now, 0));
        self.log.borrow_mut().push(format!("mic {rate}"));
        true
    }
    fn mic_read(&mut self, pcm: &mut [i16]) -> Option<usize> {
        let (rate, since, taken) = self.mic.as_mut()?;
        let new = ((self.now - *since) as u64 * *rate as u64 / 1000) as u32 - *taken;
        let n = (new as usize).min(pcm.len());
        for x in &mut pcm[..n] {
            let swell = (*taken * 16 / *rate * 7 % 23 * 300) as i16;
            *x = if *taken * 500 / *rate % 2 == 0 { swell } else { -swell };
            *taken += 1;
        }
        Some(n)
    }
    fn mic_close(&mut self) {
        if self.mic.take().is_some() { self.log.borrow_mut().push("mic off".into()); }
    }
    fn audio_open(&mut self, rate_hz: u32) -> bool {
        self.mic_close();
        let mut a = self.audio.borrow_mut();
        a.open = true;
        a.rate = rate_hz;
        a.volume = 255;
        a.opens += 1;
        a.queue.clear();
        true
    }
    fn audio_write(&mut self, pcm: &[i16]) -> usize {
        let mut a = self.audio.borrow_mut();
        if !a.open { return 0; }
        let n = pcm.len().min(AUDIO_QUEUE - a.queue.len());
        a.loudest = a.loudest.max(a.volume);
        a.queue.extend(pcm[..n].iter().copied());
        n
    }
    fn audio_space(&self) -> usize {
        let a = self.audio.borrow();
        if a.open { AUDIO_QUEUE - a.queue.len() } else { 0 }
    }
    fn audio_set_volume(&mut self, v: u8) { self.audio.borrow_mut().volume = v; }
    fn audio_close(&mut self) {
        let mut a = self.audio.borrow_mut();
        if a.open { a.closes += 1; }
        a.open = false;
        a.queue.clear();
    }
    // `radio`: where it is, whether the last search failed, when it is ready. Like the real one it searches 2 MHz at a time.
    fn radio_open(&mut self) -> bool {
        self.radio = Some((MIN_KHZ, false, self.now));
        self.radio_volume = 0;
        true
    }
    fn radio_start(&mut self, khz: u32, seek: i32) -> bool {
        let found = (1..=20).map(|i| khz as i32 + i * 100 * seek.signum()).find(|k| RADIO_STATIONS.contains(&(*k as u32)));
        let at = if seek == 0 { khz } else { found.unwrap_or(khz as i32 + 2100 * seek.signum()) as u32 };
        self.radio = Some((at.clamp(MIN_KHZ, 108_000), seek != 0 && found.is_none(), self.now + 100));
        true
    }
    fn radio_status(&mut self) -> Option<sc_abi::RadioStatus> {
        let (khz, failed, _) = self.radio.filter(|r| self.now >= r.2)?;
        let station = !failed && RADIO_STATIONS.contains(&khz);
        Some(sc_abi::RadioStatus { khz, level: if station { 220 } else { 112 }, flags: station as u32 * 3 | (self.radio_volume > 0) as u32 * 4, rssi: 0, offset: 0 })
    }
    fn radio_close(&mut self) {
        self.radio = None;
    }
    fn radio_volume(&mut self, level: u8) -> bool {
        self.radio_volume = level;
        self.log.borrow_mut().push(format!("radio volume {level}"));
        self.radio.is_some()
    }
    fn bt_status(&mut self) -> Option<sc_hal::BtStatus> { Some(sc_hal::BtStatus { stage: 12, controller: Some(sc_hal::BtController { address_ok: true, ..Default::default() }), ..Default::default() }) }
    fn bt_button(&mut self) -> Option<u16> {
        let script = &mut self.sh.borrow_mut().script;
        let Some(&Step::Media(k)) = script.first() else { return None };
        script.remove(0);
        Some(k)
    }
    fn bt_pair_poll(&mut self) -> Option<sc_hal::BtPair> { Some(sc_hal::BtPair::Paired) }
    fn bt_file_offer(&mut self) -> Option<(&[u8], Option<u32>)> {
        let o = &self.offer;
        (o.size > 0 && self.now >= o.at && o.given.is_none()).then_some((b"photo.jpg", Some(o.size as u32)))
    }
    fn bt_file_answer(&mut self, accept: bool) {
        self.log.borrow_mut().push(format!("bt answer {accept} at {}", self.now));
        if accept { self.offer.given = Some(0) } else { self.offer.size = 0 }
    }
    fn bt_file(&mut self) -> Option<sc_hal::BtPart<'_>> {
        let o = &mut self.offer;
        let given = o.given.filter(|&n| n < o.size && self.now % 100 < 4)?;
        o.part = vec![1; (o.size - given).min(1000)];
        let last = given + o.part.len() == o.size;
        Some(sc_hal::BtPart { name: b"photo.jpg", data: &o.part, first: given == 0, end: last.then_some(true) })
    }
    fn bt_file_done(&mut self, stored: bool) {
        let o = &mut self.offer;
        o.given = o.given.map(|n| if stored { n + o.part.len() } else { o.size });
    }
    fn bt_send_start(&mut self, name: &[u8], size: usize) -> bool {
        self.bt = SimBt { size, ..Default::default() };
        self.log.borrow_mut().push(format!("bt send {} {size}", String::from_utf8_lossy(name)));
        true
    }
    fn bt_send_want(&mut self) -> Option<(u32, &mut [u8])> {
        let (at, left) = (self.bt.data.len(), self.bt.size - self.bt.data.len());
        self.bt.part = vec![0; left.min(1000)];
        (left > 0).then_some((at as u32, &mut self.bt.part[..]))
    }
    fn bt_send_loaded(&mut self, ok: bool) {
        assert!(ok, "the file can be read");
        let part = std::mem::take(&mut self.bt.part);
        self.bt.data.extend(part);
        if self.bt.data.len() == self.bt.size {
            let sum: u32 = self.bt.data.iter().map(|&b| b as u32).sum();
            self.log.borrow_mut().push(format!("bt sent {sum}"));
        }
    }
    fn bt_send_poll(&mut self) -> sc_hal::BtSend {
        match (self.bt.data.len() * 100).checked_div(self.bt.size) {
            None => sc_hal::BtSend::Idle,
            Some(100) => sc_hal::BtSend::Done,
            Some(p) => sc_hal::BtSend::Busy(p as u8),
        }
    }
    fn bt_send_cancel(&mut self) {
        if self.bt.data.len() < self.bt.size {
            self.bt = SimBt::default();
            self.log.borrow_mut().push("bt cancelled".into());
        }
    }
    unsafe fn call_app(_base: *mut u8, hdr: &Header, api: *const SysApi, _uri: *const u8) -> i32 {
        assert!(hdr.is_sim(), "simulator cannot execute ARM images");
        NATIVE_APPS[hdr.entry_offset as usize](api)
    }
    unsafe fn call_ext(_base: *mut u8, hdr: &Header, arg: *mut std::ffi::c_void) -> i32 {
        assert!(hdr.is_sim(), "simulator cannot execute ARM images");
        match hdr.entry_offset {
            0 => ext_wallpapers::ext_main(arg),
            _ => ext_synth::ext_main(arg),
        }
    }
}

pub type SimSystem = sc_kernel::System<SimDisplay, SimKeypad, SimStorage, SimPlatform>;

pub struct Sim { pub sh: Handle, pub log: Rc<RefCell<Vec<String>>>, pub audio: Rc<RefCell<AudioState>> }

/// Build a system and run the home screen until the script runs out. Returns shared state.
/// The shell and its UI toolkit keep global state: one simulated phone at a time, even when tests run in parallel.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Sound reaches the simulated speaker as the app gave it, not at the common loudness.
pub fn run_unleveled(sdcard: PathBuf, script: Vec<Step>) -> Sim {
    AS_IS.set(true);
    let s = run(sdcard, script);
    AS_IS.set(false);
    s
}
/// Secure connections go to the real servers with `SIM_WEB` set, otherwise unencrypted to this computer: port 993 to the first of these ports,
/// any other to the second. And the clock is set, to seconds after the beginning of 2000.
pub fn run_with_mail(sdcard: PathBuf, script: Vec<Step>, ports: (u16, u16), clock: i64) -> Sim {
    MAIL.set(Some(ports));
    sc_shell::simulate_clock(clock);
    let s = run(sdcard, script);
    MAIL.set(None);
    s
}
thread_local!(static MAIL: std::cell::Cell<Option<(u16, u16)>> = const { std::cell::Cell::new(None) });
pub enum SimTalk { Real(sc_https::Stream<'static>), Plain(std::net::TcpStream) }

thread_local!(static AS_IS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

pub fn run(sdcard: PathBuf, script: Vec<Step>) -> Sim {
    start(sdcard, script, 0..0, false, SimOffer::default())
}

/// The phone has a camera, but no picture ever comes from it.
pub fn run_blind(sdcard: PathBuf, script: Vec<Step>) -> Sim {
    start(sdcard, script, 0..0, true, SimOffer::default())
}

/// Somebody calls during `rings` (milliseconds) and gives up.
pub fn run_called(sdcard: PathBuf, script: Vec<Step>, rings: std::ops::Range<u32>) -> Sim {
    start(sdcard, script, rings, false, SimOffer::default())
}

/// The paired device offers a file of `size` bytes at `at` milliseconds; somebody may call as well.
pub fn run_offered(sdcard: PathBuf, script: Vec<Step>, at: u32, size: usize, rings: std::ops::Range<u32>) -> Sim {
    start(sdcard, script, rings, false, SimOffer { at, size, ..Default::default() })
}

/// The phone is in a network that answers codes.
pub fn run_in_network(sdcard: PathBuf, script: Vec<Step>) -> Sim {
    start_with(sdcard, script, 0..0, false, SimOffer::default(), Some(SimUssd::default()), STORE, &[], false)
}

/// The SIM requires PIN 0123 before the simulated network becomes available.
pub fn run_with_locked_sim(sdcard: PathBuf, script: Vec<Step>) -> Sim {
    start_with(sdcard, script, 0..0, false, SimOffer::default(), None, STORE, &[], true)
}

/// The store of `make store-serve`.
pub const STORE: sc_store::Source = sc_store::Source { url: "http://127.0.0.1:8017/", keys: &sc_store::KEYS };

/// Caviar gets its apps from `store`; somebody may call as well.
pub fn run_with_store(sdcard: PathBuf, script: Vec<Step>, store: sc_store::Source, rings: std::ops::Range<u32>) -> Sim {
    start_with(sdcard, script, rings, false, SimOffer::default(), None, store, &[], false)
}

/// With `bundled` packages in the firmware itself.
pub fn run_with_bundled(sdcard: PathBuf, script: Vec<Step>, bundled: &'static [&'static [u8]]) -> Sim {
    start_with(sdcard, script, 0..0, false, SimOffer::default(), None, STORE, bundled, false)
}

fn start(sdcard: PathBuf, script: Vec<Step>, rings: std::ops::Range<u32>, blind: bool, offer: SimOffer) -> Sim {
    start_with(sdcard, script, rings, blind, offer, None, STORE, &[], false)
}

/// Where the web pages for a card lie: beside it, under its name and `-web`.
pub fn web_of(sdcard: &std::path::Path) -> PathBuf {
    sdcard.with_file_name(format!("{}-web", sdcard.file_name().unwrap_or_default().to_string_lossy()))
}

fn start_with(sdcard: PathBuf, script: Vec<Step>, rings: std::ops::Range<u32>, blind: bool, offer: SimOffer, ussd: Option<SimUssd>, store: sc_store::Source, bundled: &'static [&'static [u8]], locked_sim: bool) -> Sim {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let sh = new_shared(script);
    let log = Rc::new(RefCell::new(vec![]));
    let audio = Rc::new(RefCell::new(AudioState::default()));
    let arena: &'static mut [u32] = Box::leak(vec![0u32; 512 * 1024].into_boxed_slice());
    let web = web_of(&sdcard);
    let mut sys: SimSystem = sc_kernel::System::new(
        SimDisplay::new(sh.clone()), SimKeypad::new(sh.clone()), SimStorage(sdcard),
        SimPlatform { sh: sh.clone(), now: 0, log: log.clone(), audio: audio.clone(), radio: None, radio_volume: 0, bt: SimBt::default(), mic: None, rings, blind, offer, ussd, http: None, page: None, talk: None, web, locked_sim: locked_sim.then(sc_hal::dsp::Net::default) }, arena);
    sys.leveling = !AS_IS.get();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sc_shell::run(&mut sys, sc_shell::Hooks { backlight: |_| {}, ram_exec: |_| false, cpu_info: || [0; 3], version: env!("CARGO_PKG_VERSION"), bundled, store })));
    let Err(p) = r;
    if p.downcast_ref::<ScriptDone>().is_none() { std::panic::resume_unwind(p) }
    Sim { sh, log, audio }
}

pub fn write_png(path: &std::path::Path, fb: &[u16]) {
    let mut rgb = Vec::with_capacity(fb.len() * 3);
    for &p in fb {
        rgb.extend_from_slice(&[((p >> 11) as u8) << 3, ((p >> 5) as u8 & 0x3F) << 2, (p as u8 & 0x1F) << 3]);
    }
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), W as u32, H as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
}
