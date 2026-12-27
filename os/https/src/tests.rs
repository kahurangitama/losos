use crate::{rng::Rng, trial, trust::Trust, Download, Link, Memory, Problem};
use sc_hal::Http;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

fn run(mut d: Download) -> (Vec<u8>, Result<(), Problem>) {
    let (mut all, mut buf) = (vec![], [0; 100]);
    for _ in 0..100_000 {
        match d.poll(&mut buf) {
            Http::Waiting => {}
            Http::Data(n) => all.extend_from_slice(&buf[..n]),
            Http::End => return (all, Ok(())),
            Http::Failed(p) => return (all, Err(p)),
        }
    }
    panic!("no end");
}

fn file() -> Vec<u8> {
    (0..trial::SIZE).map(|i| (i % 251) as u8).collect()
}

/// The recorded download with something else about it.
fn with(roots: &[pki_types::TrustAnchor<'static>], url: &str, now: u64, server: &'static [u8]) -> (Vec<u8>, Result<(), Problem>) {
    run(Download::start_with(roots, &mut Memory::new(), trial::Tape(server, false), url, 0, now, trial::SEED).unwrap())
}

#[test]
fn recorded_download() {
    assert_eq!(run(trial::start(&mut Memory::new()).unwrap()), (file(), Ok(())));
}

#[test]
fn wrong_date_or_root() {
    let nothing = |p| (vec![], Err(p));
    let year = 366 * 86400;
    assert_eq!(with(&trial::ROOT, trial::URL, trial::NOW - 20 * year, trial::SERVER), nothing(Problem::Date));
    assert_eq!(with(&trial::ROOT, trial::URL, trial::NOW + 200 * year, trial::SERVER), nothing(Problem::Date));
    assert_eq!(with(&crate::roots::ROOTS, trial::URL, trial::NOW, trial::SERVER), nothing(Problem::Untrusted));
}

/// Another name would change the whole recorded talk, so the certificates are asked directly.
#[test]
fn names_and_the_certificate_between() {
    let [leaf, between] = [&include_bytes!("trial/leaf.der")[..], include_bytes!("trial/mid.der")].map(pki_types::CertificateDer::from_slice);
    let ask = |name, list: &[_]| Trust::new(name, trial::NOW, &trial::ROOT, Rng::new([0; 32]), &mut [0; crate::trust::LEAF]).chain(list);
    let all = [leaf.clone(), between.clone()];
    assert_eq!(ask("store.test", &all), Ok(()));
    for name in ["store.example", "a.store.test", "test", "127.0.0.1"] {
        assert_eq!(ask(name, &all), Err(Problem::Untrusted), "{name}");
    }
    assert_eq!(ask("store.test", &[leaf]), Err(Problem::Untrusted));
    assert_eq!(ask("store.test", &[between]), Err(Problem::Untrusted));
    assert_eq!(ask("store.test", &[]), Err(Problem::Untrusted));
}

/// Wherever a byte is wrong or the connection ends, no wrong byte of the file comes out and the end is not reported.
#[test]
fn damaged_or_cut() {
    let all = trial::SERVER.len();
    for at in [10, 60, 200, 1000, 3000, all - 6000, all - 100, all - 1] {
        let mut bad = trial::SERVER.to_vec();
        bad[at] ^= 1;
        for server in [&*bad.leak(), &trial::SERVER[..at]] {
            let (got, end) = with(&trial::ROOT, trial::URL, trial::NOW, server);
            assert!(file().starts_with(&got));
            // what follows the file is only the good-bye
            assert!(end.is_err() || got.len() == trial::SIZE, "{at}: {end:?}");
        }
    }
}

#[test]
fn addresses() {
    assert_eq!(crate::parts("https://a.b/c/d?e"), Some(("a.b", "/c/d?e")));
    assert_eq!(crate::parts("https://a.b"), Some(("a.b", "/")));
    for bad in ["http://a.b/", "https:///x", "https://a@b/", "https://a:80/", "https://a/ b", "https://a/\r\nX: y"] {
        assert_eq!(crate::parts(bad), None);
    }
}

#[test]
fn a_signature_needs_a_certificate() {
    let mut leaf = [0; crate::trust::LEAF];
    let mut t = Trust::new("a.b", 0, &trial::ROOT, Rng::new([0; 32]), &mut leaf);
    assert!(embedded_tls::TlsVerifier::verify_signature(
        &mut t,
        embedded_tls::CertificateVerifyRef { signature_scheme: embedded_tls::SignatureScheme::RsaPssRsaeSha256, signature: &[] }
    )
    .is_err());
    assert!(!t.proved && t.problem == Some(Problem::Untrusted));
}

/// Somebody in between who has no certificate, leaves it out, and is right in everything else.
struct Nobody {
    out: Vec<u8>,
}
impl Link for Nobody {
    fn recv(&mut self, to: &mut [u8]) -> Option<usize> {
        let n = to.len().min(self.out.len());
        to[..n].copy_from_slice(&self.out[..n]);
        self.out.drain(..n);
        (n > 0).then_some(n)
    }
    fn send(&mut self, record: &[u8]) -> Option<usize> {
        if record[0] == 22 && self.out.is_empty() {
            self.out = answer(&record[5..]);
        }
        Some(record.len())
    }
}
fn expand(secret: &[u8], label: &str, hash: &[u8], len: usize) -> Vec<u8> {
    let info = [&[0, len as u8, 6 + label.len() as u8][..], b"tls13 ", label.as_bytes(), &[hash.len() as u8], hash].concat();
    let mut to = vec![0; len];
    hkdf::Hkdf::<Sha256>::from_prk(secret).unwrap().expand(&info, &mut to).unwrap();
    to
}
fn answer(hello: &[u8]) -> Vec<u8> {
    use aes_gcm::{aead::AeadInPlace, Aes128Gcm, KeyInit};
    use p256::elliptic_curve::sec1::ToEncodedPoint;
    let message = |kind: u8, body: &[u8]| [&[kind, 0, 0, body.len() as u8], body].concat();
    let at = hello.windows(5).position(|w| w == [0, 0x17, 0, 65, 4]).unwrap() + 4;
    let theirs = p256::PublicKey::from_sec1_bytes(&hello[at..at + 65]).unwrap();
    let ours = p256::SecretKey::from_slice(&[9; 32]).unwrap();
    let point = ours.public_key().to_encoded_point(false);
    let shared = p256::ecdh::diffie_hellman(ours.to_nonzero_scalar(), theirs.as_affine());
    let id = &hello[38..39 + hello[38] as usize];
    let extensions = [&[0, 0x2b, 0, 2, 3, 4, 0, 0x33, 0, 69, 0, 0x17, 0, 65], point.as_bytes()].concat();
    let ours = message(2, &[&[3, 3], &[5; 32][..], id, &[0x13, 1, 0, 0, extensions.len() as u8], &extensions].concat());
    let begin = [hello, &ours].concat();

    let early = hkdf::Hkdf::<Sha256>::extract(Some(&[0; 32]), &[0; 32]).0;
    let salt = expand(&early, "derived", &Sha256::digest([]), 32);
    let secret = hkdf::Hkdf::<Sha256>::extract(Some(&salt), shared.raw_secret_bytes()).0;
    let traffic = expand(&secret, "s hs traffic", &Sha256::digest(&begin), 32);
    let nothing = message(8, &[0, 0]);
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&expand(&traffic, "finished", &[], 32)).unwrap();
    mac.update(&Sha256::digest([&begin[..], &nothing].concat()));
    let mut inner = [&nothing[..], &message(20, &mac.finalize().into_bytes()), &[22]].concat();
    let head = [23, 3, 3, 0, inner.len() as u8 + 16];
    let cipher = Aes128Gcm::new_from_slice(&expand(&traffic, "key", &[], 16)).unwrap();
    let nonce = expand(&traffic, "iv", &[], 12);
    let tag = cipher.encrypt_in_place_detached(nonce[..].into(), &head, &mut inner).unwrap();
    [&[22, 3, 3, 0, ours.len() as u8][..], &ours, &head, &inner, &tag].concat()
}

#[test]
fn server_without_certificate() {
    let mut memory = Memory::new();
    let d = Download::start_with(&trial::ROOT, &mut memory, Nobody { out: vec![] }, trial::URL, 0, trial::NOW, trial::SEED).unwrap();
    // not `Network`: the TLS library itself is content with this server
    assert_eq!(run(d), (vec![], Err(Problem::Untrusted)));
}

/// Makes `trial/`: certificates and one download from `openssl s_server`. Needs OpenSSL 3 or later first in `PATH`: `cargo test -p sc-https record -- --ignored`
#[test]
#[ignore]
fn record() {
    use std::io::{Read, Write};
    use std::{net::TcpStream, process::Command, rc::Rc};
    let dir = std::env::temp_dir().join(format!("https-record-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let ssl = |args: &str| assert!(Command::new("openssl").current_dir(&dir).args(args.split(' ')).output().unwrap().status.success(), "{args}");
    let body = [format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", trial::SIZE).as_bytes(), &file()].concat();
    std::fs::write(dir.join("file"), body).unwrap();
    std::fs::write(dir.join("ca"), "basicConstraints=critical,CA:TRUE\n").unwrap();
    std::fs::write(dir.join("leaf"), "basicConstraints=CA:FALSE\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:store.test\n").unwrap();
    ssl("req -x509 -newkey rsa:4096 -nodes -keyout root.key -out root.pem -days 36500 -subj /CN=Trial_root -addext basicConstraints=critical,CA:TRUE");
    ssl("req -newkey rsa:2048 -nodes -keyout mid.key -out mid.csr -subj /CN=Trial_middle");
    ssl("x509 -req -in mid.csr -CA root.pem -CAkey root.key -days 36500 -extfile ca -out mid.pem");
    ssl("req -newkey rsa:2048 -nodes -keyout leaf.key -out leaf.csr -subj /CN=store.test");
    ssl("x509 -req -in leaf.csr -CA mid.pem -CAkey mid.key -days 36500 -extfile leaf -out leaf.pem");
    ssl("x509 -in root.pem -outform DER -out root.der");
    let der = Box::leak(Box::new(pki_types::CertificateDer::from_slice(std::fs::read(dir.join("root.der")).unwrap().leak())));
    let anchor = webpki::anchor_from_trusted_cert(der).unwrap().to_owned();
    let to = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/trial");
    std::fs::write(to.join("root-name.der"), &anchor.subject).unwrap();
    std::fs::write(to.join("root-key.der"), &anchor.subject_public_key_info).unwrap();
    for name in ["leaf", "mid"] {
        ssl(&format!("x509 -in {name}.pem -outform DER -out {}", to.join(name).with_extension("der").display()));
    }

    let mut server = Command::new("openssl")
        .current_dir(&dir)
        .args("s_server -accept 127.0.0.1:44330 -cert leaf.pem -key leaf.key -cert_chain mid.pem -HTTP -quiet -naccept 1".split(' '))
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_secs(1));
    struct Tcp(TcpStream, Rc<core::cell::RefCell<Vec<u8>>>);
    impl Link for Tcp {
        fn recv(&mut self, to: &mut [u8]) -> Option<usize> {
            let n = self.0.read(to).unwrap();
            self.1.borrow_mut().extend_from_slice(&to[..n]);
            Some(n)
        }
        fn send(&mut self, data: &[u8]) -> Option<usize> {
            Some(self.0.write(data).unwrap())
        }
    }
    let tape = Rc::new(core::cell::RefCell::new(vec![]));
    let tcp = Tcp(TcpStream::connect("127.0.0.1:44330").unwrap(), tape.clone());
    let roots = [anchor];
    let got = run(Download::start_with(&roots, &mut Memory::new(), tcp, trial::URL, 0, trial::NOW, trial::SEED).unwrap());
    let _ = server.kill();
    std::fs::write(to.join("server.bin"), &*tape.borrow()).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(got, (file(), Ok(())));
}

/// A server without encryption: says `0`, a few bytes at a time, and keeps what it was asked.
struct Open<'a>(&'a [u8], std::rc::Rc<std::cell::RefCell<Vec<u8>>>);
impl Link for Open<'_> {
    fn recv(&mut self, to: &mut [u8]) -> Option<usize> {
        let n = self.0.len().min(to.len()).min(7);
        to[..n].copy_from_slice(&self.0[..n]);
        self.0 = &self.0[n..];
        Some(n)
    }
    fn send(&mut self, data: &[u8]) -> Option<usize> {
        let n = data.len().min(5);
        self.1.borrow_mut().extend_from_slice(&data[..n]);
        Some(n)
    }
}

#[test]
fn pages_and_pictures_without_encryption() {
    use sc_hal::Want;
    let ask = |url: &str, want, says: &str| {
        let asked = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
        let r = run(Download::page_over(&mut Memory::new(), Open(says.as_bytes(), asked.clone()), url, want, 0, [0; 32]).unwrap());
        let asked = String::from_utf8(asked.take()).unwrap();
        (r.0, r.1, asked)
    };
    let (page, end, asked) = ask("http://a.test/x?y", Want::Page, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\nhello there");
    assert_eq!((&page[..], end), (&b"hello there"[..], Ok(())));
    assert!(asked.starts_with("GET /x?y HTTP/1.1\r\nHost: a.test\r\n") && asked.ends_with("Connection: close\r\n\r\n"));
    let picture = "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 3\r\n\r\nabcd";
    assert_eq!(ask("http://a.test/i", Want::Picture, picture).0, b"abc");
    assert_eq!(ask("http://a.test/i", Want::Page, picture).1, Err(Problem::Answer(415)));
    assert_eq!(ask("http://a.test/i", Want::Picture, "HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\n\r\n<svg>").1, Err(Problem::Answer(415)));
    let (place, end, _) = ask("http://a.test/", Want::Page, "HTTP/1.1 301 M\r\nLocation: https://a.test/\r\n\r\n");
    assert_eq!((&place[..], end), (&b"https://a.test/"[..], Err(Problem::Moved)));
    assert_eq!(ask("http://a.test/", Want::Page, "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\ncut").1, Err(Problem::Network));
    // files, that is packages of the store, never come this way
    assert!(matches!(Download::start(&mut Memory::new(), Open(b"", Default::default()), "http://a.test/", 0, 0, [0; 32]), Err(Problem::Address)));
}
