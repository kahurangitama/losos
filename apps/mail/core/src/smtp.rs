//! SMTP submission over implicit authenticated TLS. AUTH PLAIN or XOAUTH2,
//! ASCII envelope addresses, Unicode subjects and bodies using MIME.
use crate::*;
use crate::mime;
pub struct Smtp<T>{wire:Wire<T>,auth:bool,ready:bool,plain:bool,xoauth:bool}
pub struct Message<'a>{
    pub from:&'a str,pub to:&'a str,pub subject:&'a str,
    pub date:&'a str,pub message_id:&'a str,pub body:&'a str,
    /// The letter this one answers, `<...>`, or nothing.
    pub answers:&'a str
}
impl<T:VerifiedTls> Smtp<T>{
    pub fn connect(io:T,ehlo:&str)->Result<Self>{
        if !valid_atom(ehlo){return Err(Error::Invalid)}
        let mut s=Self{wire:Wire::new(io),auth:false,ready:false,plain:false,xoauth:false};
        s.expect(220)?;
        let mut cmd=Buf::<256>::new();write!(&mut cmd,"EHLO {}\r\n",ehlo).map_err(fmt_err)?;
        s.wire.send(cmd.as_slice())?;
        let mut plain=false;let mut xoauth=false;
        let code=s.response(|l|{
            let mut p=l.split(|&b| b==b' ');
            if p.next().map(|x|eq(x,b"AUTH")).unwrap_or(false){
                for w in p{plain|=eq(w,b"PLAIN");xoauth|=eq(w,b"XOAUTH2");}
            } Ok(())
        })?;
        if code!=250{return Err(Error::Rejected)}
        s.plain=plain;s.xoauth=xoauth;s.ready=true;Ok(s)
    }
    fn response(&mut self,mut cb:impl FnMut(&[u8])->Result<()>)->Result<u16>{
        let mut line=Buf::<1024>::new();let mut code=0u16;
        for _ in 0..64{
            self.wire.line(&mut line)?;
            let l=line.as_slice();if l.len()<3{return Err(Error::Protocol)}
            let c=number(&l[..3])? as u16;
            if !(200..=599).contains(&c)||(code!=0&&code!=c){return Err(Error::Protocol)}
            code=c;
            if l.len()==3{return Ok(code)}
            cb(&l[4..])?;
            match l[3]{b' '=>return Ok(code),b'-'=>{},_=>return Err(Error::Protocol)}
        }Err(Error::Limit)
    }
    fn expect(&mut self,code:u16)->Result<()>{
        if self.response(|_|Ok(()))?==code{Ok(())}else{Err(Error::Rejected)}
    }
    fn auth_bytes(&mut self,mechanism:&[u8],raw:&[u8])->Result<()>{
        if !self.ready||self.auth{return Err(Error::Protocol)}
        let mut encoded=Buf::<704>::new();mime::base64(raw,&mut encoded)?;
        let mut cmd=Buf::<768>::new(); cmd.extend(b"AUTH ")?;cmd.extend(mechanism)?;cmd.push(b' ')?;cmd.extend(encoded.as_slice())?;cmd.extend(b"\r\n")?;
        self.ready=false;
        let sent=self.wire.send(cmd.as_slice());cmd.wipe();encoded.wipe();sent?;
        let code=self.response(|_|Ok(()))?;
        if code==334{self.wire.send(b"\r\n")?;let _=self.response(|_|Ok(()));return Err(Error::Rejected)}
        if code!=235{return Err(Error::Rejected)}
        self.auth=true;self.ready=true;Ok(())
    }
    pub fn auth_plain(&mut self,user:&str,password:&str)->Result<()>{
        if !self.plain{return Err(Error::Unsupported)}
        if user.contains('\0')||password.contains('\0'){return Err(Error::Invalid)}
        let mut raw=Buf::<512>::new();raw.push(0)?;raw.extend(user.as_bytes())?;raw.push(0)?;raw.extend(password.as_bytes())?;
        let r=self.auth_bytes(b"PLAIN",raw.as_slice());raw.wipe();r
    }
    pub fn auth_xoauth2(&mut self,user:&str,token:&str)->Result<()>{
        if !self.xoauth{return Err(Error::Unsupported)}
        if !line_safe(user)||!line_safe(token){return Err(Error::Invalid)}
        let mut raw=Buf::<512>::new();write!(&mut raw,"user={}\x01auth=Bearer {}\x01\x01",user,token).map_err(fmt_err)?;
        let r=self.auth_bytes(b"XOAUTH2",raw.as_slice());raw.wipe();r
    }
    /// On uncertain delivery, do not retry automatically; verify Sent/server state first.
    pub fn send(&mut self,m:&Message<'_>)->Result<()>{
        if !self.ready||!self.auth{return Err(Error::Protocol)}
        if !address(m.from)||!address(m.to)||!line_safe(m.subject)||!ascii_field(m.date)||!ascii_field(m.message_id)
            ||m.date.len()>100||m.message_id.len()>200||!m.message_id.starts_with('<')||!m.message_id.ends_with('>')||m.subject.len()>240||m.answers.len()>200||!m.answers.is_empty()&&!ascii_field(m.answers){return Err(Error::Invalid)}
        self.ready=false;
        let mut cmd=Buf::<320>::new();
        write!(&mut cmd,"MAIL FROM:<{}>\r\n",m.from).map_err(fmt_err)?;
        self.wire.send(cmd.as_slice())?;self.expect(250)?;
        cmd.clear();write!(&mut cmd,"RCPT TO:<{}>\r\n",m.to).map_err(fmt_err)?;
        self.wire.send(cmd.as_slice())?;
        let code=self.response(|_|Ok(()))?;if code!=250&&code!=251&&code!=252{return Err(Error::Rejected)}
        self.wire.send(b"DATA\r\n")?;self.expect(354)?;
        // ASCII-only headers except subject, which is split at UTF-8 boundaries
        // into encoded words of <= 72 characters. No untrusted bare CR/LF.
        cmd.clear();write!(&mut cmd,"From: <{}>\r\n",m.from).map_err(fmt_err)?;self.wire.send(cmd.as_slice())?;
        cmd.clear();write!(&mut cmd,"To: <{}>\r\n",m.to).map_err(fmt_err)?;self.wire.send(cmd.as_slice())?;
        cmd.clear();write!(&mut cmd,"Date: {}\r\n",m.date).map_err(fmt_err)?;self.wire.send(cmd.as_slice())?;
        cmd.clear();if !m.answers.is_empty(){write!(&mut cmd,"In-Reply-To: {}\r\n",m.answers).map_err(fmt_err)?;self.wire.send(cmd.as_slice())?;cmd.clear();write!(&mut cmd,"References: {}\r\n",m.answers).map_err(fmt_err)?;self.wire.send(cmd.as_slice())?;cmd.clear();}
        write!(&mut cmd,"Message-ID: {}\r\nSubject:",m.message_id).map_err(fmt_err)?;self.wire.send(cmd.as_slice())?;
        let mut left=m.subject;
        while !left.is_empty(){
            let mut n=core::cmp::min(42,left.len());
            while !left.is_char_boundary(n){n-=1}
            cmd.clear();cmd.extend(b"\r\n =?UTF-8?B?")?;mime::base64(left[..n].as_bytes(),&mut cmd)?;cmd.extend(b"?=")?;
            self.wire.send(cmd.as_slice())?;left=&left[n..];
        }
        self.wire.send(b"\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n")?;
        let mut raw=Buf::<57>::new();
        let mut prev_cr=false;
        for b in m.body.bytes(){
            if prev_cr { if b==b'\n'{append_body(&mut self.wire,&mut raw,b"\r\n")?;prev_cr=false;continue} append_body(&mut self.wire,&mut raw,b"\r\n")?;prev_cr=false; }
            if b==b'\r'{prev_cr=true}else if b==b'\n'{append_body(&mut self.wire,&mut raw,b"\r\n")?}else{append_body(&mut self.wire,&mut raw,&[b])?}
        }
        if prev_cr{append_body(&mut self.wire,&mut raw,b"\r\n")?}
        if !raw.is_empty(){flush_body(&mut self.wire,&mut raw)?}
        self.wire.send(b".\r\n").map_err(|_|Error::UncertainDelivery)?;
        let code=self.response(|_|Ok(())).map_err(|_|Error::UncertainDelivery)?;
        if code!=250{return Err(Error::Rejected)}
        self.ready=true;Ok(())
    }
}
fn flush_body<T:VerifiedTls>(w:&mut Wire<T>,raw:&mut Buf<57>)->Result<()>{
    let mut line=Buf::<78>::new();mime::base64(raw.as_slice(),&mut line)?;line.extend(b"\r\n")?;w.send(line.as_slice())?;raw.clear();Ok(())
}
fn append_body<T:VerifiedTls>(w:&mut Wire<T>,raw:&mut Buf<57>,s:&[u8])->Result<()>{
    for &b in s{raw.push(b)?;if raw.len()==57{flush_body(w,raw)?}}Ok(())
}
fn ascii_field(s:&str)->bool{!s.is_empty()&&s.bytes().all(|b|(32..=126).contains(&b))}
fn valid_atom(s:&str)->bool{!s.is_empty()&&s.len()<254&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'.'||b==b'-')}
fn address(s:&str)->bool {
    if s.len()>254{return false}
    if let Some((local,domain))=s.split_once('@'){
        !local.is_empty()&&local.len()<=64&&!local.starts_with('.')&&!local.ends_with('.')&&!local.contains("..")
        &&local.bytes().all(|b|b.is_ascii_alphanumeric()||b".!#$%&'*+-/=?^_`{|}~".contains(&b))
        &&valid_atom(domain)
    }else{false}
}
