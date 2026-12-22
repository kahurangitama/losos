//! The T=0 command exchange (ISO 7816-3 §10): header, procedure bytes, data one way, status word.

/// Character transport to the card. Implementations bound every wait.
pub trait Port {
    /// Send all bytes. False if the hardware did not take them in time.
    fn send(&mut self, bytes: &[u8]) -> bool;
    /// Next byte from the card, `None` after the work waiting time.
    fn recv(&mut self) -> Option<u8>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The card (or the transmitter) went silent.
    Timeout,
    /// A byte that is no procedure byte.
    Procedure(u8),
    /// The card kept asking for more time.
    Stuck,
    /// Data longer than a short command can carry.
    Length,
}

/// The two status bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Status(pub u16);

pub enum Data<'a> {
    None,
    Out(&'a [u8]),
    /// Filled completely; its length is what the command asks for (1..=256).
    In(&'a mut [u8]),
}

/// NULL bytes accepted per command: at one per second or so, far beyond any real card operation.
const MAX_NULLS: u32 = 60;

/// Run one command. `head` = CLA INS P1 P2; P3 follows from `data`.
pub fn exchange<P: Port>(port: &mut P, head: [u8; 4], mut data: Data) -> Result<Status, Error> {
    let total = match &data {
        Data::None => 0,
        Data::Out(d) if d.len() <= 255 && !d.is_empty() => d.len(),
        Data::In(d) if d.len() <= 256 && !d.is_empty() => d.len(),
        _ => return Err(Error::Length),
    };
    let header = [head[0], head[1], head[2], head[3], total as u8];
    send(port, &header)?;
    let ins = head[1];
    let (mut done, mut nulls) = (0, 0);
    loop {
        let b = port.recv().ok_or(Error::Timeout)?;
        let n = if b == 0x60 {
            nulls += 1;
            if nulls > MAX_NULLS {
                return Err(Error::Stuck);
            }
            continue;
        } else if b & 0xf0 == 0x60 || b & 0xf0 == 0x90 {
            let sw2 = port.recv().ok_or(Error::Timeout)?;
            return Ok(Status((b as u16) << 8 | sw2 as u16));
        } else if b == ins || b == ins ^ 1 {
            total - done
        } else if b == !ins || b == !(ins ^ 1) {
            1
        } else {
            return Err(Error::Procedure(b));
        };
        if n == 0 || done + n > total {
            return Err(Error::Procedure(b));
        }
        match &mut data {
            Data::Out(d) => send(port, &d[done..done + n])?,
            Data::In(d) => {
                for x in d[done..done + n].iter_mut() {
                    *x = port.recv().ok_or(Error::Timeout)?;
                }
            }
            Data::None => return Err(Error::Procedure(b)),
        }
        done += n;
    }
}

fn send<P: Port>(port: &mut P, b: &[u8]) -> Result<(), Error> {
    if port.send(b) { Ok(()) } else { Err(Error::Timeout) }
}
