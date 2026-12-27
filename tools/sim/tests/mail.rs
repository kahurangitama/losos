//! The mail app against a small server on this computer. Alone in its process, for the app keeps its data in statics.
use sim::{parse_script, run_with_mail};
use std::{fs, io::{BufRead, BufReader, Read, Write}, net::{TcpListener, TcpStream}, path::PathBuf, sync::{Arc, Mutex}, time::{SystemTime, UNIX_EPOCH}};

type Said = Arc<Mutex<Vec<String>>>;

struct Letter {
    uid: u32,
    flags: &'static str,
    head: String,
    fields: String,
    body: String,
}

fn letters() -> Vec<Letter> {
    let mut all: Vec<Letter> = (1..=23)
        .map(|i| Letter {
            uid: 100 + i,
            flags: "\\Seen",
            head: format!("From: \"News {i}\" <news{i}@shop.example>\r\nSubject: Number {i}\r\nDate: Mon, {} Dec 2026 10:{i:02}:00 +0200\r\n\r\n", 1 + i % 27),
            fields: "Content-Type: text/plain\r\nMessage-ID: <n@shop.example>\r\n\r\n".into(),
            body: format!("Text {i}\r\n"),
        })
        .collect();
    // a newsletter as they are: long, in two shapes, the text first
    let text: String = (1..=60).map(|i| format!("Рядок {i} листа про знижки на все.\r\n")).collect();
    all.push(Letter {
        uid: 200,
        flags: "\\Flagged",
        head: "From: =?UTF-8?B?0J7Qu9C10L3QsCDQmtC+0LLQsNC70Yw=?= <olena@x.ua>\r\nSubject: =?UTF-8?B?0JfRg9GB0YLRgNGW0Ycg0YMg0LLRltCy0YLQvtGA0L7Qug==?=\r\nDate: Mon, 28 Dec 2026 09:15:00 +0200\r\n\r\n".into(),
        fields: "Content-Type: multipart/alternative;\r\n boundary=\"b\"\r\nMessage-ID: <first@x.ua>\r\nReply-To: Olena <olena.k@x.ua>\r\n\r\n".into(),
        body: format!("--b\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{text}\r\n--b\r\nContent-Type: text/html\r\n\r\n{}\r\n--b--\r\n", "<p>x</p>".repeat(9000)),
    });
    all
}

fn imap(s: TcpStream, said: Said) {
    let all = letters();
    let mut out = s.try_clone().unwrap();
    let mut lines = BufReader::new(s);
    out.write_all(b"* OK ready\r\n").unwrap();
    let mut line = String::new();
    while { line.clear(); lines.read_line(&mut line).unwrap_or(0) > 0 } {
        said.lock().unwrap().push(line.trim_end().into());
        let (tag, cmd) = line.trim_end().split_once(' ').unwrap();
        let mut answer = vec![];
        let mut status = "OK done";
        if cmd.starts_with("LOGIN") {
            if cmd != "LOGIN \"e@x.ua\" \"abc\"" { status = "NO wrong"; }
        } else if cmd == "CAPABILITY" {
            answer.extend(b"* CAPABILITY IMAP4rev1 MOVE\r\n");
        } else if cmd.starts_with("SELECT") {
            answer.extend(format!("* {} EXISTS\r\n* OK [UIDVALIDITY 5] fine\r\n", all.len()).bytes());
        } else if cmd.starts_with("LIST") {
            answer.extend("* LIST (\\HasNoChildren) \"/\" \"INBOX\"\r\n* LIST (\\Trash) \"/\" \"[Gmail]/&BBoEPgRIBDgEOg-\"\r\n* LIST (\\Noselect) \"/\" \"[Gmail]\"\r\n* LIST () \"/\" \"&BCAEPgQxBD4EQgQw-\"\r\n".bytes());
        } else if let Some(r) = cmd.strip_prefix("FETCH ") {
            let (a, b) = r.split_once(' ').unwrap().0.split_once(':').unwrap();
            for n in a.parse::<usize>().unwrap()..=b.parse().unwrap() {
                let l = &all[n - 1];
                answer.extend(format!("* {n} FETCH (UID {} FLAGS ({}) BODY[HEADER.FIELDS (FROM SUBJECT DATE)] {{{}}}\r\n{})\r\n", l.uid, l.flags, l.head.len(), l.head).bytes());
            }
        } else if let Some(r) = cmd.strip_prefix("UID FETCH ") {
            let l = all.iter().find(|l| r.starts_with(&l.uid.to_string())).unwrap();
            let part = r.split_once("BODY.PEEK[TEXT]<").unwrap().1.split_once('>').unwrap().0;
            let (from, len) = part.split_once('.').map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())).unwrap();
            let body = &l.body.as_bytes()[from.min(l.body.len())..(from + len).min(l.body.len())];
            answer.extend(format!("* 1 FETCH (UID {}", l.uid).bytes());
            if r.contains("HEADER.FIELDS") {
                answer.extend(format!(" BODY[HEADER.FIELDS (CONTENT-TYPE CONTENT-TRANSFER-ENCODING MESSAGE-ID REPLY-TO TO)] {{{}}}\r\n{}", l.fields.len(), l.fields).bytes());
            }
            answer.extend(format!(" BODY[TEXT]<{from}> {{{}}}\r\n", body.len()).bytes());
            answer.extend(body);
            answer.extend(b")\r\n");
        }
        answer.extend(format!("{tag} {status}\r\n").bytes());
        if out.write_all(&answer).is_err() {
            return;
        }
    }
}

fn smtp(s: TcpStream, said: Said) {
    let mut out = s.try_clone().unwrap();
    let mut lines = BufReader::new(s);
    out.write_all(b"220 ready\r\n").unwrap();
    let (mut line, mut data) = (String::new(), false);
    while { line.clear(); lines.read_line(&mut line).unwrap_or(0) > 0 } {
        let l = line.trim_end();
        said.lock().unwrap().push(l.into());
        let answer = match l {
            "." if data => { data = false; "250 taken" }
            _ if data => continue,
            "DATA" => { data = true; "354 go on" }
            _ if l.starts_with("EHLO") => "250-here\r\n250 AUTH PLAIN LOGIN",
            _ if l.starts_with("AUTH") => "235 in",
            _ => "250 fine",
        };
        out.write_all(format!("{answer}\r\n").as_bytes()).unwrap();
    }
}

fn serve(what: fn(TcpStream, Said)) -> (u16, Said) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let said = Said::default();
    let log = said.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let log = log.clone();
            std::thread::spawn(move || what(s, log));
        }
    });
    (port, said)
}

#[test]
fn a_mailbox_is_read_answered_and_tidied() {
    let ns = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let sd = std::env::temp_dir().join(format!("sc6531e-sim-mail-{}-{ns}", std::process::id()));
    fs::create_dir_all(sd.join(".losos/apps")).unwrap();
    let mut s = mkapp::AppSpec { id: "com.sc6531e.mail".into(), name: "Mail".into(), permissions: sc_abi::perm::INTERNET, ..Default::default() };
    if std::env::var_os("SHOTS_UK").is_some() {
        s.languages = vec!["uk".into()];
    }
    fs::write(sd.join(".losos/apps/mail.cvr"), mkapp::sim_app(&s, 12).unwrap()).unwrap();
    let ((i, asked), (o, sent)) = (serve(imap), serve(smtp));
    let steps = [
        "ok,wait60,down,down,down,down,down,ok,wait100,ok,wait100,snap",
        // e@x.ua and the password abc
        "ok,wait50,3,3,wait400,star,9,9,wait400,1,wait400,8,8,wait400,2,wait400,snap,ok,wait50",
        "ok,wait50,2,wait400,2,2,wait400,2,2,2,wait400,ok,wait50,snap,softl,wait400,snap",
        // the newest letter, down to its end, back
        "ok,wait400,snap,down,down,down,wait50,snap",
        // an answer: "ad"
        "ok,wait50,2,wait400,3,wait400,snap,ok,wait50,snap,softl,wait600,snap,ok,wait100,softr,wait100",
        // older letters, and the mailboxes
        "up,wait50,snap,ok,wait300,snap,softl,wait50,snap,down,down,ok,wait300,snap,softr,wait50",
        // the first letter to the trash
        "down,wait50,softl,wait50,up,up,ok,wait50,snap,ok,wait400,snap,softr,wait100",
    ];
    // 28 December 2026, 12:30
    let r = run_with_mail(sd.clone(), parse_script(&steps.join(",")).unwrap(), (i, o), 851_776_200);
    for (n, f) in r.sh.borrow().snapshots.iter().enumerate() {
        if let Ok(d) = std::env::var("SHOTS") {
            sim::write_png(&PathBuf::from(d).join(format!("mail{n:02}.png")), f);
        }
    }
    println!("{:?} left {:?}", r.log.borrow(), r.sh.borrow().script.len());
    let (asked, sent) = (asked.lock().unwrap().join("\n"), sent.lock().unwrap().join("\n"));
    println!("{asked}\n-----\n{sent}");
    for want in ["A4 FETCH 5:24 (UID FLAGS BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)])\nA5 UID FETCH 200", "LOGIN \"e@x.ua\" \"abc\"", "FETCH 5:24 (UID FLAGS", "UID FETCH 200", "UID STORE 200 +FLAGS.SILENT (\\Seen)", "UID STORE 200 +FLAGS.SILENT (\\Answered)", "FETCH 1:4 (UID", "UID MOVE "] {
        assert!(asked.contains(want), "{want}");
    }
    assert_eq!(asked.matches("BODY.PEEK[TEXT]<").count(), 1, "the HTML half of the letter is not fetched");
    for want in ["MAIL FROM:<e@x.ua>", "RCPT TO:<olena.k@x.ua>", "In-Reply-To: <first@x.ua>", "Date: Mon, 28 Dec 2026 12:", "\nQWQ="] {
        assert!(sent.contains(want), "{want}");
    }
    // nothing on the card tells the password
    let mut all = vec![];
    for f in fs::read_dir(sd.join(".losos/data")).into_iter().flatten().flatten().flat_map(|d| fs::read_dir(d.path()).into_iter().flatten().flatten()) {
        fs::File::open(f.path()).unwrap().read_to_end(&mut all).unwrap();
    }
    assert!(all.windows(6).any(|w| w == b"e@x.ua") && !all.windows(4).any(|w| w == b"\x03abc"));
}
