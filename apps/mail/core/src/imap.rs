//! A serial, bounded IMAP4rev1-compatible subset. IMAP4rev2-only ESEARCH
//! is not implemented. Reconnect after any error other than a clean rejection.
use crate::*;
use core::cell::{Cell,RefCell};
const MAX_LINES: usize = 4096;
const MAX_LITERAL: usize = 65536;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mailbox { pub uid_validity: u32, pub exists: u32 }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State { Connected, Authenticated, Selected, Dead }
pub struct Imap<T> { wire: Wire<T>, tag: u32, state: State }
impl<T: VerifiedTls> Imap<T> {
    pub fn connect(io:T) -> Result<Self> {
        let mut c = Self { wire:Wire::new(io),tag:0,state:State::Connected };
        let mut line=Buf::<1024>::new(); c.wire.line(&mut line)?;
        let mut w=line.as_slice().split(|&b| b==b' ');
        if w.next()!=Some(b"*".as_slice()) {return Err(Error::Protocol)}
        match w.next() {
            Some(x) if eq(x,b"OK")=>{},
            Some(x) if eq(x,b"PREAUTH")=>c.state=State::Authenticated,
            _=>return Err(Error::Rejected)
        }; Ok(c)
    }
    fn begin(&mut self, cmd:&[u8]) -> Result<Buf<16>> {
        if self.state==State::Dead {return Err(Error::Protocol)}
        self.tag=self.tag.checked_add(1).ok_or(Error::Limit)?;
        let mut tag=Buf::new(); tag.push(b'A')?; push_number(&mut tag,self.tag)?;
        self.state=State::Dead; // restored only after a complete tagged response
        self.wire.send(tag.as_slice())?; self.wire.send(b" ")?; self.wire.send(cmd)?; self.wire.send(b"\r\n")?; Ok(tag)
    }
    fn command(&mut self, cmd:&[u8], mut line_cb:impl FnMut(&[u8])->Result<()>, mut literal_cb:impl FnMut(&[u8])->Result<()>) -> Result<()> {
        let previous=self.state;
        let tag=self.begin(cmd)?;
        let mut line=Buf::<1024>::new();
        let mut continuation=false;
        for _ in 0..MAX_LINES {
            self.wire.line(&mut line)?;
            let bytes=line.as_slice();
            let mut words=bytes.split(|&b|b==b' ');
            let first=words.next().unwrap_or(b"");
            if !continuation && eq(first,tag.as_slice()) {
                let status=words.next().ok_or(Error::Protocol)?;
                if eq(status,b"OK") { self.state=previous; return Ok(()) }
                if eq(status,b"NO") || eq(status,b"BAD") {self.state=previous; return Err(Error::Rejected)}
                return Err(Error::Protocol);
            }
            if !continuation && first==b"*" && words.next().map(|s|eq(s,b"BYE")).unwrap_or(false) {return Err(Error::Closed)}
            if !continuation && first==b"+" {return Err(Error::Unsupported)}
            if !continuation && first!=b"*" {return Err(Error::Protocol)}
            line_cb(bytes)?;
            if let Some(n)=literal_length(bytes)? {
                if n>MAX_LITERAL {return Err(Error::Limit)}
                self.wire.literal(n, &mut literal_cb)?;
                continuation=true;
            } else { continuation=false; }
        }
        Err(Error::Limit)
    }
    pub fn capability<const N:usize>(&mut self, out:&mut Buf<N>) -> Result<()> {
        out.clear(); self.command(b"CAPABILITY",|l|{
            if l.get(..13).map(|b|eq(b,b"* CAPABILITY ")).unwrap_or(false) {out.extend(&l[13..])?;} Ok(())
        }, |_|Err(Error::Protocol))
    }
    pub fn login(&mut self, user:&str, secret:&str)->Result<()> {
        if self.state!=State::Connected{return Err(Error::Protocol)}
        let mut cmd=Buf::<512>::new();
        cmd.extend(b"LOGIN ")?; quoted(&mut cmd,user)?; cmd.push(b' ')?; quoted(&mut cmd,secret)?;
        let r=self.command(cmd.as_slice(), |_|Ok(()), |_|Err(Error::Protocol));
        cmd.wipe();
        if r.is_ok(){self.state=State::Authenticated} r
    }
    /// XOAUTH2 with SASL-IR. Caller obtains and refreshes the token externally.
    /// A continuation challenge is unsupported; discard this session on error.
    pub fn auth_xoauth2(&mut self,user:&str,token:&str)->Result<()> {
        if self.state!=State::Connected || !line_safe(user) || !line_safe(token){return Err(Error::Invalid)}
        let mut cap=Buf::<512>::new(); self.capability(&mut cap)?;
        let has=|word:&[u8]| cap.as_slice().split(|&b|b==b' ').any(|w|eq(w,word));
        if !has(b"SASL-IR") || !has(b"AUTH=XOAUTH2"){return Err(Error::Unsupported)}
        let mut raw=Buf::<512>::new();write!(&mut raw,"user={}\x01auth=Bearer {}\x01\x01",user,token).map_err(fmt_err)?;
        let mut cmd=Buf::<736>::new();cmd.extend(b"AUTHENTICATE XOAUTH2 ")?; crate::mime::base64(raw.as_slice(),&mut cmd)?;raw.wipe();
        let r=self.command(cmd.as_slice(),|_|Ok(()),|_|Err(Error::Protocol));cmd.wipe();
        if r.is_ok(){self.state=State::Authenticated}r
    }
    /// The mailboxes: their marks (`\\HasNoChildren \\Sent`) and names as the server wants them back. A name sent as a literal is left out.
    pub fn list(&mut self,mut on:impl FnMut(&[u8],&[u8]))->Result<()> {
        if !matches!(self.state,State::Authenticated|State::Selected){return Err(Error::Protocol)}
        self.command(b"LIST \"\" \"*\"",|l|{
            if let Some((marks,name))=l.get(..7).filter(|b|eq(b,b"* LIST ")).and_then(|_|mailbox(&l[7..])){on(marks,name)}
            Ok(())
        },|_|Ok(()))
    }
    pub fn select(&mut self, mailbox:&str)->Result<Mailbox>{
        if !matches!(self.state,State::Authenticated|State::Selected){return Err(Error::Protocol)}
        let mut cmd=Buf::<256>::new();cmd.extend(b"SELECT ")?;quoted(&mut cmd,mailbox)?;
        let mut m=Mailbox::default();
        self.command(cmd.as_slice(),|l|{
            for (at,w) in l.windows(13).enumerate() { if eq(w,b"[UIDVALIDITY ") { let i=at+13; if let Some(end)=l[i..].iter().position(|&x|x==b']'){m.uid_validity=number(&l[i..i+end])?;} break; } }
            let mut p=l.split(|&x|x==b' ');
            if p.next()==Some(b"*".as_slice()) {let n=p.next(); if p.next().map(|x|eq(x,b"EXISTS")).unwrap_or(false){m.exists=number(n.ok_or(Error::Protocol)?)?;}}
            Ok(())
        }, |_|Err(Error::Protocol))?;
        if m.uid_validity==0{self.state=State::Dead;return Err(Error::Protocol)}
        self.state=State::Selected;Ok(m)
    }
    /// Collect latest N UIDs, not the entire mailbox. Server search lines are bounded to 1024 bytes.
    /// Use sequence windows to avoid large SEARCH ALL responses.
    pub fn search_window<const N:usize>(&mut self, first_seq:u32,last_seq:u32,out:&mut [u32;N])->Result<usize>{
        if self.state!=State::Selected || first_seq==0 || last_seq<first_seq || N==0{return Err(Error::Invalid)}
        out.fill(0); let mut cmd=Buf::<64>::new();
        write!(&mut cmd,"UID SEARCH {}:{}",first_seq,last_seq).map_err(fmt_err)?;
        let mut len=0;let mut found=false;
        self.command(cmd.as_slice(),|l|{
            let mut p=l.split(|&b|b==b' ');
            if p.next()==Some(b"*".as_slice()) && p.next().map(|x|eq(x,b"SEARCH")).unwrap_or(false){
                found=true;
                for s in p.filter(|s|!s.is_empty()) {let id=number(s)?; if id==0{return Err(Error::Protocol)}
                    if len<N{out[len]=id;len+=1;}else {return Err(Error::Limit)}
                }
            } Ok(())
        }, |_|Err(Error::Protocol))?; if !found{return Err(Error::Unsupported)} Ok(len)
    }
    /// Fetch a single bounded partial message or header; verifies returned UID.
    /// A server response larger than N fails and poisons the connection.
    pub fn fetch<const N:usize>(&mut self,uid:u32,part:Part,offset:u32,out:&mut Buf<N>)->Result<()>{
        if self.state!=State::Selected || uid==0 || N==0 || N>MAX_LITERAL {return Err(Error::Invalid)}
        let section=match part {Part::Header=>"HEADER",Part::Body=>"TEXT",Part::Raw=>""};
        let mut cmd=Buf::<96>::new();
        write!(&mut cmd,"UID FETCH {} (UID BODY.PEEK[{}]<{}.{}>)",uid,section,offset,N).map_err(fmt_err)?;
        out.clear();
        let mut seen_uid=0u32;
        let mut marker=Buf::<64>::new();write!(&mut marker,"BODY[{}]<{}>",section,offset).map_err(fmt_err)?;
        let mut candidate=false;
        let mut literal_count=0;
        // Track only one BODY response; reject ambiguous responses, UID either before or after literal.
        let r=self.command(cmd.as_slice(),|l|{
            let upper_match=l.windows(marker.len()).any(|x|eq(x,marker.as_slice()));
            let has_literal=literal_length(l)?.is_some();
            if has_literal&&!upper_match{return Err(Error::Protocol)}
            if upper_match {
                if candidate{return Err(Error::Protocol)}
                candidate=true;
                if has_literal{literal_count+=1;}
            }
            if candidate && (upper_match || !l.starts_with(b"* ")) {
                if let Some(n)=find_uid(l)?{seen_uid=n;}
            }
            Ok(())
        },|bytes|out.extend(bytes));
        if r.is_err(){out.clear();return r}
        if !candidate || seen_uid!=uid || literal_count!=1 {out.clear();return Err(Error::Missing)}
        Ok(())
    }
    /// What the letters `first..=last` say of themselves: UID, flags and the fields that make a list. In one question, for every answer of
    /// the mobile internet takes a second.
    pub fn heads(&mut self,first:u32,last:u32,on:&mut dyn FnMut(&Head,&[u8]))->Result<()>{
        if self.state!=State::Selected||first==0||last<first{return Err(Error::Invalid)}
        let mut cmd=Buf::<128>::new();
        write!(&mut cmd,"FETCH {}:{} (UID FLAGS BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)])",first,last).map_err(fmt_err)?;
        let fields=RefCell::new((Head::default(),Buf::<2048>::new(),false));
        self.command(cmd.as_slice(),|l|{
            let mut f=fields.borrow_mut();
            let (head,text,open)=&mut *f;
            if let Some(seq)=fetched(l){
                if *open{on(head,text.as_slice())}
                (*head,*open)=(Head{seq,..Head::default()},true);text.clear();
            }else if l.starts_with(b"* "){return Ok(())}
            if *open{head.read(l)?;}
            Ok(())
        },|b|{
            // of a header that long the end is left out
            let mut f=fields.borrow_mut();let n=b.len().min(2048-f.1.len());f.1.extend(&b[..n])
        })?;
        let f=fields.borrow();
        if f.2{on(&f.0,f.1.as_slice())}
        Ok(())
    }
    /// `len` bytes of the text of a letter from `from` on into `text`, and with the first of them the fields that tell how to read it into
    /// `fields`. How many bytes came: fewer than `len` at the end.
    pub fn text(&mut self,uid:u32,from:u32,len:u32,fields:&mut Buf<2048>,text:&mut dyn FnMut(&[u8])->Result<()>)->Result<u32>{
        if self.state!=State::Selected||uid==0||len==0||len as usize>MAX_LITERAL{return Err(Error::Invalid)}
        let mut cmd=Buf::<192>::new();
        write!(&mut cmd,"UID FETCH {} (UID ",uid).map_err(fmt_err)?;
        if from==0{fields.clear();cmd.extend(b"BODY.PEEK[HEADER.FIELDS (CONTENT-TYPE CONTENT-TRANSFER-ENCODING MESSAGE-ID REPLY-TO TO)] ")?}
        write!(&mut cmd,"BODY.PEEK[TEXT]<{}.{}>)",from,len).map_err(fmt_err)?;
        let is_text=Cell::new(false);let got=Cell::new(0u32);let mut seen=None;
        self.command(cmd.as_slice(),|l|{
            // the last section named in the line is the one that follows it
            let at=|w:&[u8]|l.windows(w.len()).rposition(|x|eq(x,w));
            if at(b"BODY[").is_some(){is_text.set(at(b"BODY[TEXT]")>at(b"BODY[HEADER"))}
            if let Some(u)=find_uid(l)?{seen=Some(u)}
            Ok(())
        },|b|{
            if is_text.get(){got.set(got.get()+b.len() as u32);text(b)}
            else{let n=b.len().min(2048-fields.len());fields.extend(&b[..n])}
        })?;
        if seen!=Some(uid){return Err(Error::Missing)}
        Ok(got.get())
    }
    /// Set or take away a flag such as `\\Seen`.
    pub fn flag(&mut self,uid:u32,flag:&str,on:bool)->Result<()>{
        if self.state!=State::Selected||uid==0{return Err(Error::Invalid)}
        let mut cmd=Buf::<80>::new();
        write!(&mut cmd,"UID STORE {} {}FLAGS.SILENT ({})",uid,if on{"+"}else{"-"},flag).map_err(fmt_err)?;
        self.command(cmd.as_slice(), |_|Ok(()), |_|Err(Error::Protocol))
    }
    /// Move a letter to another mailbox. Without `MOVE` it is copied and marked as deleted here; it goes for good when a mail program on a
    /// computer cleans up.
    pub fn move_to(&mut self,uid:u32,mailbox:&str,can_move:bool)->Result<()>{
        if self.state!=State::Selected||uid==0{return Err(Error::Invalid)}
        let mut cmd=Buf::<256>::new();
        write!(&mut cmd,"UID {} {} ",if can_move{"MOVE"}else{"COPY"},uid).map_err(fmt_err)?;quoted(&mut cmd,mailbox)?;
        self.command(cmd.as_slice(), |_|Ok(()), |_|Err(Error::Protocol))?;
        if can_move{Ok(())}else{self.flag(uid,"\\Deleted",true)}
    }
    pub fn noop(&mut self)->Result<()>{self.command(b"NOOP", |_|Ok(()), |_|Err(Error::Protocol))}
}
#[derive(Clone,Copy,Debug)] pub enum Part{Header,Body,Raw}
fn literal_length(l:&[u8])->Result<Option<usize>> {
    if l.last()!=Some(&b'}'){return Ok(None)}
    let i=l.iter().rposition(|&b|b==b'{').ok_or(Error::Protocol)?;
    let n=number(&l[i+1..l.len()-1])?;
    Ok(Some(usize::try_from(n).map_err(|_|Error::Limit)?))
}
fn find_uid(l:&[u8])->Result<Option<u32>> {
    for i in 0..l.len().saturating_sub(4) {
        if (i==0||l[i-1]==b'('||l[i-1]==b' ') && eq(&l[i..i+4],b"UID "){
            let rest=&l[i+4..]; let n=rest.iter().position(|b|!b.is_ascii_digit()).unwrap_or(rest.len());
            return Ok(Some(number(&rest[..n])?))
        }
    } Ok(None)
}

/// Of a letter in a list.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct Head{pub seq:u32,pub uid:u32,pub seen:bool,pub flagged:bool,pub answered:bool,pub deleted:bool}
impl Head{
    fn read(&mut self,l:&[u8])->Result<()>{
        if let Some(u)=find_uid(l)?{self.uid=u}
        let has=|w:&[u8]|l.windows(w.len()).any(|x|eq(x,w));
        self.seen|=has(b"\\Seen");self.flagged|=has(b"\\Flagged");self.answered|=has(b"\\Answered");self.deleted|=has(b"\\Deleted");
        Ok(())
    }
}
/// The number in `* 5 FETCH (`.
fn fetched(l:&[u8])->Option<u32>{
    let mut p=l.strip_prefix(b"* ")?.splitn(3,|&b|b==b' ');
    let n=number(p.next()?).ok()?;
    p.next().filter(|w|eq(w,b"FETCH")).map(|_|n)
}
/// Marks and name of `(\\Marks) "/" "Name"`.
fn mailbox(l:&[u8])->Option<(&[u8],&[u8])>{
    let l=l.strip_prefix(b"(")?;
    let end=l.iter().position(|&b|b==b')')?;
    let (marks,rest)=(&l[..end],l[end+1..].strip_prefix(b" ")?);
    // the separator: "x" (one letter, or an escaped one) or NIL
    let rest=if rest.starts_with(b"\""){let n=if rest.get(1)==Some(&b'\\'){4}else{3};rest.get(n..)?}else{rest.get(3..)?};
    let name=rest.strip_prefix(b" ")?;
    let name=if let Some(n)=name.strip_prefix(b"\""){n.strip_suffix(b"\"")?}else{name};
    (!name.is_empty()&&!name.contains(&b'{')&&!name.contains(&b'\\')).then_some((marks,name))
}
