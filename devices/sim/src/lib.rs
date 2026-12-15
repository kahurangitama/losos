//! Host "device". Implements the HAL on std so the whole OS stack (kernel, appmgr, UI, apps)
//! can run and be tested without hardware. Apps are native fns selected by `FLAG_SIM_NATIVE`.
use sc_abi::{key, AppHeader, SysApi, FLAG_SIM_NATIVE};
use sc_hal::{Display, Error, KeyEvent, Keypad, Platform, Storage};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

pub const W: u16 = 240;
pub const H: u16 = 320;

/// Table of host-native apps; `.app` entry_offset indexes into it.
pub static NATIVE_APPS: &[extern "C" fn(*const SysApi) -> i32] = &[app_counter::app_main];

pub struct Shared {
    pub fb: Vec<u16>,
    pub script: Vec<Step>,
    pub snapshots: Vec<Vec<u16>>,
    pub finished: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Key(u16),
    Snap,
}

pub type Handle = Rc<RefCell<Shared>>;

pub fn new_shared(script: Vec<Step>) -> Handle {
    Rc::new(RefCell::new(Shared { fb: vec![0; W as usize * H as usize], script, snapshots: vec![], finished: false }))
}

pub fn parse_script(s: &str) -> Result<Vec<Step>, String> {
    s.split(',').filter(|t| !t.is_empty()).map(|t| {
        Ok(match t {
            "snap" => Step::Snap,
            "up" => Step::Key(key::UP),
            "down" => Step::Key(key::DOWN),
            "left" => Step::Key(key::LEFT),
            "right" => Step::Key(key::RIGHT),
            "ok" => Step::Key(key::OK),
            "end" => Step::Key(key::END),
            "softl" => Step::Key(key::SOFT_L),
            "softr" => Step::Key(key::SOFT_R),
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
}

/// Virtual clock: `idle` advances time instantly. Exits the idle loop of the OS once the
/// key script is exhausted (there is nothing left that could wake the system).
pub struct SimPlatform { pub sh: Handle, pub now: u32, pub log: Rc<RefCell<Vec<String>>> }
#[derive(Debug)]
pub struct ScriptDone;

impl Platform for SimPlatform {
    fn millis(&self) -> u32 { self.now }
    fn idle(&mut self, ms: u32) {
        self.now = self.now.wrapping_add(ms);
        if self.sh.borrow().finished {
            std::panic::resume_unwind(Box::new(ScriptDone)); // no panic hook involved
        }
    }
    fn log(&mut self, msg: &str) { self.log.borrow_mut().push(msg.to_string()); }
    unsafe fn call_app(_base: *mut u8, hdr: &AppHeader, api: *const SysApi) -> i32 {
        assert!(hdr.flags & FLAG_SIM_NATIVE != 0, "simulator cannot execute ARM images");
        NATIVE_APPS[hdr.entry_offset as usize](api)
    }
}

pub type SimSystem = sc_kernel::System<SimDisplay, SimKeypad, SimStorage, SimPlatform>;

pub struct Sim { pub sh: Handle, pub log: Rc<RefCell<Vec<String>>> }

/// Build a system and run the home screen until the script runs out. Returns shared state.
pub fn run(sdcard: PathBuf, script: Vec<Step>) -> Sim {
    let sh = new_shared(script);
    let log = Rc::new(RefCell::new(vec![]));
    let arena: &'static mut [u32] = Box::leak(vec![0u32; 16 * 1024].into_boxed_slice());
    let mut sys: SimSystem = sc_kernel::System::new(
        SimDisplay::new(sh.clone()), SimKeypad::new(sh.clone()), SimStorage(sdcard),
        SimPlatform { sh: sh.clone(), now: 0, log: log.clone() }, arena);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sc_ui::run(&mut sys)));
    let Err(p) = r;
    if p.downcast_ref::<ScriptDone>().is_none() { std::panic::resume_unwind(p) }
    Sim { sh, log }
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
