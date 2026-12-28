#![no_std]
#![forbid(unsafe_code)]
use core::fmt::{self, Write};

pub mod charset;
pub mod imap;
pub mod smtp;
pub mod mime;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error { Io, Closed, Limit, Invalid, Protocol, Rejected, Missing, Unsupported, UncertainDelivery }
pub type Result<T> = core::result::Result<T, Error>;

/// Implement ONLY over an established, hostname- and certificate-verified TLS
/// connection (TLS >=1.2). Adapter enforces deadlines; 0 means EOF.
/// Never expose cleartext TCP through this trait. No custom TLS in this crate.
pub trait VerifiedTls {
    fn read(&mut self, out: &mut [u8]) -> Result<usize>;
    fn write_all(&mut self, bytes: &[u8]) -> Result<()>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Buf<const N: usize> { bytes: [u8; N], len: usize }
impl<const N: usize> Buf<N> {
    pub const fn new() -> Self { Self { bytes: [0; N], len: 0 } }
    pub fn clear(&mut self) { self.len = 0; }
    pub fn wipe(&mut self) { self.bytes.fill(0); self.len = 0; }
    pub fn push(&mut self, b: u8) -> Result<()> { self.extend(&[b]) }
    pub fn extend(&mut self, b: &[u8]) -> Result<()> {
        if b.len() > N - self.len { return Err(Error::Limit); }
        self.bytes[self.len..self.len+b.len()].copy_from_slice(b);
        self.len += b.len(); Ok(())
    }
    pub fn as_slice(&self) -> &[u8] { &self.bytes[..self.len] }
    pub fn len(&self) -> usize { self.len }
    pub fn is_empty(&self) -> bool { self.len == 0 }
    pub fn text(&self) -> Result<&str> { core::str::from_utf8(self.as_slice()).map_err(|_| Error::Invalid) }
}
impl<const N: usize> Default for Buf<N> { fn default() -> Self { Self::new() } }
impl<const N: usize> fmt::Write for Buf<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result { self.extend(s.as_bytes()).map_err(|_| fmt::Error) }
}
pub(crate) fn fmt_err(_: fmt::Error) -> Error { Error::Limit }
pub(crate) fn number(s: &[u8]) -> Result<u32> {
    if s.is_empty() { return Err(Error::Invalid); }
    let mut n = 0u32;
    for &b in s {
        if !b.is_ascii_digit() { return Err(Error::Invalid); }
        n = n.checked_mul(10).and_then(|v| v.checked_add((b-b'0') as u32)).ok_or(Error::Limit)?;
    } Ok(n)
}
pub(crate) fn eq(a: &[u8], b: &[u8]) -> bool { a.eq_ignore_ascii_case(b) }
pub(crate) fn quoted<const N: usize>(b: &mut Buf<N>, s: &str) -> Result<()> {
    b.push(b'"')?;
    for c in s.bytes() {
        if !(32..=126).contains(&c) { return Err(Error::Invalid); }
        if c == b'"' || c == b'\\' { b.push(b'\\')?; }
        b.push(c)?;
    } b.push(b'"')
}
pub(crate) fn line_safe(s: &str) -> bool { s.bytes().all(|b| b >= 32 && b != 127) }
pub(crate) struct Wire<T> { pub io: T, buf: [u8; 256], pos: usize, end: usize }
impl<T: VerifiedTls> Wire<T> {
    pub fn new(io: T) -> Self { Self { io, buf: [0;256], pos:0, end:0 } }
    fn fill(&mut self) -> Result<()> {
        if self.pos == self.end {
            self.end = self.io.read(&mut self.buf)?;
            if self.end == 0 { return Err(Error::Closed); }
            if self.end > self.buf.len() { return Err(Error::Io); }
            self.pos = 0;
        } Ok(())
    }
    fn byte(&mut self) -> Result<u8> { self.fill()?; let b=self.buf[self.pos]; self.pos+=1; Ok(b) }
    pub fn line<const N: usize>(&mut self, out: &mut Buf<N>) -> Result<()> {
        out.clear();
        loop { let b = self.byte()?;
            if b == b'\r' { if self.byte()? != b'\n' {return Err(Error::Protocol)} return Ok(()); }
            if b == b'\n' || b == 0 { return Err(Error::Protocol); }
            out.push(b)?;
        }
    }
    pub fn literal(&mut self, mut n: usize, mut f: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        while n != 0 { self.fill()?; let k=core::cmp::min(n,self.end-self.pos);
            f(&self.buf[self.pos..self.pos+k])?; self.pos+=k; n-=k;
        } Ok(())
    }
    pub fn send(&mut self, data: &[u8]) -> Result<()> { self.io.write_all(data) }
}
pub(crate) fn push_number<const N:usize>(b:&mut Buf<N>, n:u32) -> Result<()> { write!(b,"{}",n).map_err(fmt_err) }
