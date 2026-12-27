//! Allocation-free MIME primitives. Does not traverse multipart trees.
use crate::*;
use crate::charset::{self,Charset};
const B64:&[u8;64]=b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn base64<const N:usize>(input:&[u8],out:&mut Buf<N>)->Result<()>{
    for t in input.chunks(3) {
        let a=t[0];let b=*t.get(1).unwrap_or(&0);let c=*t.get(2).unwrap_or(&0);
        out.extend(&[B64[(a>>2) as usize],B64[(((a&3)<<4)|(b>>4)) as usize],
            if t.len()>1{B64[(((b&15)<<2)|(c>>6))as usize]}else{b'='},
            if t.len()>2{B64[(c&63)as usize]}else{b'='}])?;
    } Ok(())
}
pub fn decode_base64(input:&[u8],mut emit:impl FnMut(&[u8])->Result<()>)->Result<()>{
    let mut q=[0u8;4];let mut n=0;let mut ended=false;
    for &b in input {
        if b.is_ascii_whitespace(){continue}
        if ended{return Err(Error::Invalid)}
        q[n]=if b==b'='{64}else{B64.iter().position(|&v|v==b).ok_or(Error::Invalid)? as u8};
        n+=1;
        if n==4{
            if q[0]>=64||q[1]>=64||(q[2]==64&&q[3]!=64){return Err(Error::Invalid)}
            let a=(q[0]<<2)|(q[1]>>4); let b=(q[1]<<4)|((q[2]&63)>>2);let c=(q[2]<<6)|(q[3]&63);
            let count=if q[2]==64 {if q[1]&15!=0{return Err(Error::Invalid)} 1}else if q[3]==64{if q[2]&3!=0{return Err(Error::Invalid)}2}else{3};
            emit(&[a,b,c][..count])?;ended=count!=3;n=0;
        }
    } if n!=0{return Err(Error::Invalid)} Ok(())
}
fn hex(b:u8)->Result<u8>{match b{b'0'..=b'9'=>Ok(b-b'0'),b'a'..=b'f'=>Ok(b-b'a'+10),b'A'..=b'F'=>Ok(b-b'A'+10),_=>Err(Error::Invalid)}}
pub fn decode_qp(input:&[u8],header:bool,mut emit:impl FnMut(&[u8])->Result<()>)->Result<()>{
    let mut i=0;
    while i<input.len(){
        let b=input[i]; i+=1;
        if b==b'=' {
            let p=input.get(i..i+2).ok_or(Error::Invalid)?;i+=2;
            if p==b"\r\n" && !header{continue}
            emit(&[(hex(p[0])?<<4)|hex(p[1])?])?;
        }else{emit(&[if header&&b==b'_'{b' '}else{b}])?;}
    } Ok(())
}
/// Get first occurrence of header field, unfold continuation lines.
pub fn header<const N:usize>(raw:&[u8],name:&[u8],out:&mut Buf<N>)->Result<bool>{
    out.clear();let mut found=false;
    for line in raw.split(|&b|b==b'\n') {
        let l=line.strip_suffix(b"\r").unwrap_or(line);
        if l.is_empty(){break}
        if l[0]==b' '||l[0]==b'\t' {
            if found{out.push(b' ')?;out.extend(trim(l))?;} continue
        }
        if found{break}
        if let Some(i)=l.iter().position(|&b|b==b':'){
            if eq(&l[..i],name){found=true;out.extend(trim(&l[i+1..]))?;}
        }
    } Ok(found)
}
fn trim(mut s:&[u8])->&[u8]{
    while s.first().map(|b|b.is_ascii_whitespace()).unwrap_or(false){s=&s[1..]}
    while s.last().map(|b|b.is_ascii_whitespace()).unwrap_or(false){s=&s[..s.len()-1]}
    s
}
/// A header as text: encoded words (RFC 2047) in the alphabets we know, white space between two of them left out. What is broken is shown as
/// it is; what does not fit is left out.
pub fn decode_words<const N:usize>(raw:&[u8],out:&mut Buf<N>){
    out.clear();
    // bytes of the words so far: a letter may be divided between two of them
    let mut held=Buf::<256>::new();let mut set=Charset::Utf8;
    let mut i=0;let mut last_word=false;
    while i<raw.len(){
        if last_word{
            let n=raw[i..].iter().take_while(|b|b.is_ascii_whitespace()).count();
            if raw[i+n..].starts_with(b"=?"){i+=n}
        }
        if let Some((name,code,text,len))=word(&raw[i..]){
            let new=Charset::named(name.split(|&b|b==b'*').next().unwrap_or(name));
            if new!=set{show(set,&mut held,out,true);set=new;}
            let mut add=|s:&[u8]|{ if held.extend(s).is_err(){show(set,&mut held,out,false);held.extend(s)?;} Ok(()) };
            // broken words end early, what came before is kept
            let _=if code|32==b'b'{decode_base64(text,&mut add)}else{decode_qp(text,true,&mut add)};
            i+=len;last_word=true;
        }else{
            if last_word{show(set,&mut held,out,true);last_word=false}
            let n=1+raw[i+1..].iter().position(|&b|b==b'=').unwrap_or(raw.len()-i-1);
            // unencoded letters are UTF-8 today
            charset::read(Charset::Utf8,&raw[i..i+n],&mut |s|put(s,out));
            i+=n;
        }
    }
    show(set,&mut held,out,true);
}
/// Alphabet, code, contents and length of the encoded word at the beginning.
fn word(raw:&[u8])->Option<(&[u8],u8,&[u8],usize)>{
    let tail=raw.strip_prefix(b"=?")?;
    let a=tail.iter().position(|&b|b==b'?')?;
    let code=*tail.get(a+1)?;
    if !matches!(code,b'b'|b'B'|b'q'|b'Q')||tail.get(a+2)!=Some(&b'?'){return None}
    let rest=&tail[a+3..];let end=rest.windows(2).position(|x|x==b"?=")?;
    Some((&tail[..a],code,&rest[..end],2+a+3+end+2))
}
fn show<const N:usize>(set:Charset,held:&mut Buf<256>,out:&mut Buf<N>,last:bool){
    let left=charset::read(set,held.as_slice(),&mut |s|put(s,out));
    let mut rest=[0;4];let n=held.len();
    rest[..left].copy_from_slice(&held.as_slice()[n-left..]);held.clear();
    if left>0{if last{put("?",out)}else{let _=held.extend(&rest[..left]);}}
}
fn put<const N:usize>(s:&str,out:&mut Buf<N>){
    for c in s.chars(){
        let c=if c.is_control(){' '}else{c};
        if out.len()+c.len_utf8()>N{return}
        let _=out.extend(c.encode_utf8(&mut [0;4]).as_bytes());
    }
}
