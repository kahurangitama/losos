use losos_mail::{*,imap::{Imap,Part},smtp::{Smtp,Message},mime};
use std::{cell::RefCell,rc::Rc};
struct Mock{data:Vec<u8>,pos:usize,writes:Rc<RefCell<Vec<u8>>>}
impl VerifiedTls for Mock{
    fn read(&mut self,out:&mut [u8])->Result<usize>{
        let n=out.len().min(7).min(self.data.len()-self.pos);out[..n].copy_from_slice(&self.data[self.pos..self.pos+n]);self.pos+=n;Ok(n)
    }
    fn write_all(&mut self,b:&[u8])->Result<()>{self.writes.borrow_mut().extend_from_slice(b);Ok(())}
}
fn mock(data:&[u8])->(Mock,Rc<RefCell<Vec<u8>>>){
    let writes=Rc::new(RefCell::new(vec![]));
    (Mock{data:data.to_vec(),pos:0,writes:writes.clone()},writes)
}
#[test]fn imap_session(){
    let (m,w)=mock(b"* OK IMAP\r\nA1 OK welcome\r\n* 8 EXISTS\r\n* OK [UIDVALIDITY 42] valid\r\nA2 OK selected\r\n* SEARCH 99 103\r\nA3 OK search\r\n* 1 FETCH (BODY[HEADER]<0> {5}\r\nHello UID 99)\r\nA4 OK fetch\r\nA5 OK seen\r\n");
    let mut c=Imap::connect(m).unwrap();c.login("user","a\"b").unwrap();
    let b=c.select("INBOX").unwrap();assert_eq!((b.uid_validity,b.exists),(42,8));
    let mut ids=[0;4];assert_eq!(c.search_window(1,4,&mut ids).unwrap(),2);assert_eq!(&ids[..2],&[99,103]);
    let mut out=Buf::<32>::new();c.fetch(99,Part::Header,0,&mut out).unwrap();assert_eq!(out.as_slice(),b"Hello");
    c.flag(99,"\\Seen",true).unwrap();let b=w.borrow();let s=std::str::from_utf8(&b).unwrap();assert!(s.contains("LOGIN \"user\" \"a\\\"b\""));assert!(s.contains("BODY.PEEK[HEADER]<0.32>"));
}
#[test]fn wrong_uid_discarded(){
    let (m,_)=mock(b"* PREAUTH ok\r\n* OK [UIDVALIDITY 1] x\r\nA1 OK select\r\n* 1 FETCH (UID 8 BODY[TEXT]<0> {3}\r\nabc)\r\nA2 OK done\r\n");
    let mut c=Imap::connect(m).unwrap();c.select("INBOX").unwrap();let mut o=Buf::<16>::new();
    assert_eq!(c.fetch(9,Part::Body,0,&mut o),Err(Error::Missing));assert!(o.is_empty());
}
#[test]fn imap_injection_rejected(){
    let (m,w)=mock(b"* OK hi\r\n");let mut c=Imap::connect(m).unwrap();
    assert_eq!(c.login("abc\r\nNOOP","secret"),Err(Error::Invalid));assert!(w.borrow().is_empty());
}
#[test]fn smtp_session(){
    let (m,w)=mock(b"220 ready\r\n250-server\r\n250 AUTH PLAIN XOAUTH2\r\n235 auth\r\n250 from\r\n250 to\r\n354 data\r\n250 sent\r\n");
    let mut c=Smtp::connect(m,"losos.local").unwrap();c.auth_plain("user","pass").unwrap();
    c.send(&Message{from:"u@example.com",to:"v@example.com",subject:"Привіт",date:"Sun, 27 Dec 2026 23:00:00 +0200",message_id:"<1@example.com>",body:".Hello\nworld",answers:"<0@example.com>"}).unwrap();
    let b=w.borrow();let s=std::str::from_utf8(&b).unwrap();assert!(s.contains("AUTH PLAIN AHVzZXIAcGFzcw==\r\n"));assert!(s.contains("=?UTF-8?B?")&&s.contains("In-Reply-To: <0@example.com>\r\n"));assert!(s.ends_with("LkhlbGxvDQp3b3JsZA==\r\n.\r\n"));
}
#[test]fn delivery_uncertain(){
    let (m,_)=mock(b"220 ready\r\n250 AUTH PLAIN\r\n235 auth\r\n250 from\r\n250 to\r\n354 data\r\n");
    let mut s=Smtp::connect(m,"losos").unwrap();s.auth_plain("u","p").unwrap();
    let a=Message{from:"u@a",to:"v@b",subject:"x",date:"Sun, 27 Dec 2026 23:00:00 +0200",message_id:"<x@a>",body:"abc",answers:""};
    assert_eq!(s.send(&a),Err(Error::UncertainDelivery));assert_eq!(s.send(&a),Err(Error::Protocol));
}
#[test]fn mime_roundtrips(){
    let mut encoded=Buf::<128>::new();let mut decoded=Buf::<128>::new();
    mime::base64("Привіт, LOSOS!".as_bytes(),&mut encoded).unwrap();
    mime::decode_base64(encoded.as_slice(),|b|decoded.extend(b)).unwrap();assert_eq!(decoded.text().unwrap(),"Привіт, LOSOS!");
    mime::decode_words(b"=?UTF-8?B?0J/RgNC40LLRltGC?= =?UTF-8?Q?_LOSOS?=",&mut decoded);assert_eq!(decoded.text().unwrap(),"Привіт LOSOS");
    assert!(mime::decode_base64(b"AA=A",|_|Ok(())).is_err());
    assert!(mime::header(b"Subject: one\r\n two\r\nFrom: a\r\n\r\n",b"subject",&mut decoded).unwrap());assert_eq!(decoded.text().unwrap(),"one two");
}
#[test]fn bounded_buf(){let mut b=Buf::<2>::new();b.extend(b"ab").unwrap();assert_eq!(b.push(3),Err(Error::Limit));assert_eq!(b.as_slice(),b"ab");}

#[test]fn xoauth2_imap(){
    let (m,w)=mock(b"* OK hi\r\n* CAPABILITY IMAP4rev1 SASL-IR AUTH=XOAUTH2\r\nA1 OK cap\r\nA2 OK auth\r\n* LIST () \"/\" \"INBOX\"\r\nA3 OK list\r\n");
    let mut c=Imap::connect(m).unwrap();c.auth_xoauth2("user","token").unwrap();
    let mut seen=false;c.list(|_,n|seen=n==b"INBOX").unwrap();assert!(seen);
    assert!(w.borrow().windows(21).any(|p|p==b"AUTHENTICATE XOAUTH2 "));
}
#[test]fn oversized_literal_poison(){
    let (m,_)=mock(b"* PREAUTH ok\r\n* OK [UIDVALIDITY 1] x\r\nA1 OK select\r\n* 1 FETCH (UID 8 BODY[TEXT]<0> {5}\r\nabcde)\r\nA2 OK done\r\n");
    let mut c=Imap::connect(m).unwrap();c.select("INBOX").unwrap();let mut out=Buf::<3>::new();
    assert_eq!(c.fetch(8,Part::Body,0,&mut out),Err(Error::Limit));assert!(out.is_empty());
    assert_eq!(c.noop(),Err(Error::Protocol));
}

// ---- what was added to the original
#[test]fn words_in_other_alphabets_and_broken_ones(){
    let mut o=Buf::<64>::new();let mut is=|raw:&[u8],want:&str|{mime::decode_words(raw,&mut o);assert_eq!(o.text().unwrap(),want)};
    is(b"=?windows-1251?B?yui/4g==?= <a@b.ua>","Київ <a@b.ua>");
    is(b"=?koi8-u?Q?=EB=C9=A7=D7?= =?koi8-u?Q?_!?=","Київ !");
    // a letter divided between two words
    is(b"=?utf-8?B?0JrQuNGX0A==?= =?utf-8?B?sg==?=","Київ");
    is("Без коду = 5".as_bytes(),"Без коду = 5");
    is(b"=?utf-8?B?****?= x"," x");
    is(b"a =?utf-8?X?b?= =?","a =?utf-8?X?b?= =?");
    is(&[b'x';100],&"x".repeat(64));
}
const SELECTED:&str="* PREAUTH ok\r\n* 9 EXISTS\r\n* OK [UIDVALIDITY 1] x\r\nA1 OK select\r\n";
fn selected(rest:&str)->(Imap<Mock>,Rc<RefCell<Vec<u8>>>){
    let (m,w)=mock(format!("{SELECTED}{rest}").as_bytes());let mut c=Imap::connect(m).unwrap();c.select("INBOX").unwrap();(c,w)
}
#[test]fn heads_come_in_any_order(){
    let h="From: a\r\nSubject: b\r\n\r\n";let n=h.len();
    let (mut c,w)=selected(&format!("* 8 FETCH (UID 70 FLAGS (\\Seen \\Flagged) BODY[HEADER.FIELDS (FROM SUBJECT DATE)] {{{n}}}\r\n{h})\r\n* 3 RECENT\r\n* 9 FETCH (BODY[HEADER.FIELDS (\"FROM\" \"SUBJECT\" \"DATE\")] {{{n}}}\r\n{h} FLAGS () UID 71)\r\nA2 OK done\r\n"));
    let mut all=vec![];c.heads(8,9,&mut |h,f|all.push((*h,f.len()))).unwrap();
    assert_eq!(all.len(),2);assert_eq!((all[0].0.uid,all[0].0.seen,all[0].0.flagged,all[0].1),(70,true,true,n));
    assert_eq!((all[1].0.seq,all[1].0.uid,all[1].0.seen,all[1].1),(9,71,false,n));
    assert!(String::from_utf8_lossy(&w.borrow()).contains("FETCH 8:9 (UID FLAGS BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)])"));
}
#[test]fn text_and_its_fields(){
    let (mut c,_)=selected("* 8 FETCH (UID 70 BODY[HEADER.FIELDS (CONTENT-TYPE)] {8}\r\nT: x\r\n\r\n BODY[TEXT]<0> {5}\r\nHello)\r\nA2 OK\r\n* 8 FETCH (UID 70 BODY[TEXT]<5> \"\")\r\nA3 OK\r\nA4 OK\r\n");
    let mut f=Buf::<2048>::new();let mut t=vec![];
    assert_eq!(c.text(70,0,5,&mut f,&mut |b|{t.extend_from_slice(b);Ok(())}),Ok(5));
    assert_eq!((f.as_slice(),&t[..]),(&b"T: x\r\n\r\n"[..],&b"Hello"[..]));
    assert_eq!(c.text(70,5,5,&mut f,&mut |_|panic!()),Ok(0));
    assert_eq!(c.text(70,0,5,&mut f,&mut |_|panic!()),Err(Error::Missing));
}
#[test]fn mailboxes_and_moving(){
    let (mut c,w)=selected("* LIST (\\HasNoChildren \\Trash) \"/\" \"[Gmail]/&BBo-\"\r\n* LIST () NIL Work\r\n* LIST () \"/\" {3}\r\na\"b\r\nA2 OK\r\nA3 OK\r\nA4 OK\r\nA5 OK\r\n");
    let mut all=vec![];c.list(|m,n|all.push((String::from_utf8_lossy(m).into_owned(),String::from_utf8_lossy(n).into_owned()))).unwrap();
    assert_eq!(all,[("\\HasNoChildren \\Trash".into(),"[Gmail]/&BBo-".into()),("".to_string(),"Work".to_string())]);
    c.move_to(7,"Bin",true).unwrap();c.move_to(8,"Bin",false).unwrap();
    let s=String::from_utf8_lossy(&w.borrow()).into_owned();
    assert!(s.contains("UID MOVE 7 \"Bin\"")&&s.contains("UID COPY 8 \"Bin\"\r\nA5 UID STORE 8 +FLAGS.SILENT (\\Deleted)"),"{s}");
}
