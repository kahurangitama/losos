use sc_fat::{Mounted, Removable};
use sc_hal::{BlockDevice, Error, Storage};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};

/// One test at a time: the "card slot" is global (the factory is a plain function pointer).
static SLOT: Mutex<()> = Mutex::new(());
static CARD_IN: AtomicBool = AtomicBool::new(false);
static NOW: AtomicU32 = AtomicU32::new(0);
static MAKES: AtomicU32 = AtomicU32::new(0);
static IMAGE: OnceLock<Vec<u8>> = OnceLock::new();

struct Card(Vec<u8>);
impl BlockDevice for Card {
    fn read_block(&mut self, lba: u32, buf: &mut [u8; 512]) -> Result<(), Error> {
        let o = lba as usize * 512;
        buf.copy_from_slice(self.0.get(o..o + 512).ok_or(Error::Io)?);
        Ok(())
    }
}

fn make() -> Card {
    MAKES.fetch_add(1, SeqCst);
    Card(if CARD_IN.load(SeqCst) { IMAGE.get_or_init(|| mkapp::fatimg::build(&[("t.sexy", b"hi")]).unwrap()).clone() } else { Vec::new() })
}
fn clock() -> u32 {
    NOW.load(SeqCst)
}

#[test]
fn works_without_a_card_and_picks_it_up_later() {
    let _g = SLOT.lock().unwrap();
    CARD_IN.store(false, SeqCst);
    NOW.store(1000, SeqCst);
    MAKES.store(0, SeqCst);
    let mut st = Removable::new(make, clock);
    assert!(st.card_missing() && !st.present());
    assert_eq!(MAKES.load(SeqCst), 1);
    // every operation fails like a missing folder, nothing panics
    assert_eq!(st.list("/", &mut |_, _| {}), Err(Error::NotFound));
    assert_eq!(st.read("/apps/T.SEX", 0, &mut [0; 4]), Err(Error::NotFound));
    assert_eq!(st.write_file("/x", b"1"), Err(Error::NotFound));
    assert!(st.space("/").is_none() && st.raw_device().is_none());
    // looking for a card takes long, so it is not tried again at once, even if one is there now
    CARD_IN.store(true, SeqCst);
    NOW.store(5000, SeqCst);
    assert!(!st.retry_mount());
    assert_eq!(MAKES.load(SeqCst), 1, "no new attempt inside the gap");
    NOW.store(30_000, SeqCst);
    assert!(st.retry_mount(), "the card is found after the gap");
    assert!(!st.card_missing());
    let mut buf = [0u8; 2];
    assert_eq!(st.read("/apps/T.SEX", 0, &mut buf), Ok(2));
    assert_eq!(&buf, b"hi");
    // a mounted card is never probed again
    NOW.store(100_000, SeqCst);
    assert!(!st.retry_mount());
    assert_eq!(MAKES.load(SeqCst), 2);
}

#[test]
fn the_phone_memory_is_still_listed_in_the_root_without_a_card() {
    let _g = SLOT.lock().unwrap();
    CARD_IN.store(false, SeqCst);
    let card = Removable::new(make, clock);
    // the second volume ("Phone memory") is a plain FAT volume that is always there
    CARD_IN.store(true, SeqCst);
    let phone = sc_fat::Fat::new(make()).unwrap();
    let mut m = Mounted::new(card, "Phone memory", Some(phone));
    let mut names = Vec::new();
    assert!(m.list_ex("/", &mut |n, _, d| names.push((n.to_string(), d))).is_ok(), "no error for the root");
    assert_eq!(names, [("Phone memory".to_string(), true)]);
    let mut long = Vec::new();
    assert!(m.list_long("/", &mut |n, _, d| long.push((n.to_string(), d))).is_ok());
    assert_eq!(long, names);
    // a folder of the missing card is an error, a folder of the phone memory works
    assert!(m.list_ex("/apps", &mut |_, _, _| {}).is_err());
    assert!(m.list_ex("/Phone memory/apps", &mut |_, _, _| {}).is_ok());
    assert!(m.card_missing());
}
