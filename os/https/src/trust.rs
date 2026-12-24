//! Is this really the server that was asked for? Certificates up to a known root, name, dates, and the proof that the server has the key.
use crate::{rng::Rng, rsa, Problem};
use core::fmt::{Debug, Formatter};
use embedded_tls::{Aes128GcmSha256, CertificateEntryRef, CertificateRef, CertificateVerifyRef, CryptoProvider, CryptoRngCore};
use embedded_tls::{SignatureScheme, TlsError, TlsVerifier};
use p256::ecdsa::signature::hazmat::PrehashVerifier;
use sha2::{Digest, Sha256, Sha384, Sha512};
use pki_types::{alg_id, AlgorithmIdentifier, CertificateDer, InvalidSignature, ServerName, SignatureVerificationAlgorithm, TrustAnchor, UnixTime};
use webpki::{EndEntityCert, Error, KeyUsage};

/// Longest certificate of a server.
pub const LEAF: usize = 4096;

struct Kind {
    key: AlgorithmIdentifier,
    signature: AlgorithmIdentifier,
    valid: fn(&[u8], &[u8], &[u8]) -> bool,
}
impl Debug for Kind {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        f.write_str("Kind")
    }
}
impl SignatureVerificationAlgorithm for Kind {
    fn verify_signature(&self, key: &[u8], message: &[u8], signature: &[u8]) -> Result<(), InvalidSignature> {
        (self.valid)(key, message, signature).then_some(()).ok_or(InvalidSignature)
    }
    fn public_key_alg_id(&self) -> AlgorithmIdentifier {
        self.key
    }
    fn signature_alg_id(&self) -> AlgorithmIdentifier {
        self.signature
    }
}

/// `DigestInfo` of SHA-256, SHA-384 and SHA-512: they differ in the lengths and the last byte of the name.
const fn info(name: u8, len: u8) -> [u8; 19] {
    [0x30, len + 17, 0x30, 0x0d, 6, 9, 0x60, 0x86, 0x48, 1, 0x65, 3, 4, 2, name, 5, 0, 4, len]
}
fn p256<H: Digest>(key: &[u8], message: &[u8], signature: &[u8]) -> bool {
    use p256::ecdsa::{Signature, VerifyingKey};
    let (Ok(key), Ok(s)) = (VerifyingKey::from_sec1_bytes(key), Signature::from_der(signature)) else { return false };
    key.verify_prehash(&H::digest(message), &s).is_ok()
}
fn p384<H: Digest>(key: &[u8], message: &[u8], signature: &[u8]) -> bool {
    use p384::ecdsa::{Signature, VerifyingKey};
    let (Ok(key), Ok(s)) = (VerifyingKey::from_sec1_bytes(key), Signature::from_der(signature)) else { return false };
    key.verify_prehash(&H::digest(message), &s).is_ok()
}

static P256_SHA256: Kind = Kind { key: alg_id::ECDSA_P256, signature: alg_id::ECDSA_SHA256, valid: p256::<Sha256> };
static P256_SHA384: Kind = Kind { key: alg_id::ECDSA_P256, signature: alg_id::ECDSA_SHA384, valid: p256::<Sha384> };
static P384_SHA256: Kind = Kind { key: alg_id::ECDSA_P384, signature: alg_id::ECDSA_SHA256, valid: p384::<Sha256> };
static P384_SHA384: Kind = Kind { key: alg_id::ECDSA_P384, signature: alg_id::ECDSA_SHA384, valid: p384::<Sha384> };
static RSA_SHA256: Kind = Kind {
    key: alg_id::RSA_ENCRYPTION,
    signature: alg_id::RSA_PKCS1_SHA256,
    valid: |k, m, s| rsa::pkcs1::<Sha256>(k, m, s, &info(1, 32)),
};
static RSA_SHA384: Kind = Kind {
    key: alg_id::RSA_ENCRYPTION,
    signature: alg_id::RSA_PKCS1_SHA384,
    valid: |k, m, s| rsa::pkcs1::<Sha384>(k, m, s, &info(2, 48)),
};
static RSA_SHA512: Kind = Kind {
    key: alg_id::RSA_ENCRYPTION,
    signature: alg_id::RSA_PKCS1_SHA512,
    valid: |k, m, s| rsa::pkcs1::<Sha512>(k, m, s, &info(3, 64)),
};
static PSS_SHA256: Kind = Kind { key: alg_id::RSA_ENCRYPTION, signature: alg_id::RSA_PSS_SHA256, valid: rsa::pss::<Sha256> };
static PSS_SHA384: Kind = Kind { key: alg_id::RSA_ENCRYPTION, signature: alg_id::RSA_PSS_SHA384, valid: rsa::pss::<Sha384> };
static PSS_SHA512: Kind = Kind { key: alg_id::RSA_ENCRYPTION, signature: alg_id::RSA_PSS_SHA512, valid: rsa::pss::<Sha512> };

/// What certificates may be signed with.
static IN_CERTIFICATES: [&dyn SignatureVerificationAlgorithm; 7] =
    [&P256_SHA256, &P256_SHA384, &P384_SHA256, &P384_SHA384, &RSA_SHA256, &RSA_SHA384, &RSA_SHA512];

/// What a server may prove its key with: TLS 1.3 does not allow PKCS #1 v1.5 here.
fn in_handshake(scheme: SignatureScheme) -> Option<&'static Kind> {
    Some(match scheme {
        SignatureScheme::EcdsaSecp256r1Sha256 => &P256_SHA256,
        SignatureScheme::EcdsaSecp384r1Sha384 => &P384_SHA384,
        SignatureScheme::RsaPssRsaeSha256 => &PSS_SHA256,
        SignatureScheme::RsaPssRsaeSha384 => &PSS_SHA384,
        SignatureScheme::RsaPssRsaeSha512 => &PSS_SHA512,
        _ => return None,
    })
}

pub struct Trust<'a> {
    pub host: &'a str,
    /// Seconds since 1970.
    pub now: u64,
    pub roots: &'a [TrustAnchor<'a>],
    pub rng: Rng,
    /// The server's certificate, once it is known to be good, and the hash of the handshake up to it.
    leaf: &'a mut [u8; LEAF],
    seen: Option<(usize, [u8; 32])>,
    /// Certificate and signature were both there and good. **The TLS library does not notice when a server sends neither.**
    pub proved: bool,
    pub problem: Option<Problem>,
}

impl<'a> Trust<'a> {
    pub fn new(host: &'a str, now: u64, roots: &'a [TrustAnchor<'a>], rng: Rng, leaf: &'a mut [u8; LEAF]) -> Self {
        Self { host, now, roots, rng, leaf, seen: None, proved: false, problem: None }
    }

    pub fn chain(&self, certificates: &[CertificateDer<'_>]) -> Result<(), Problem> {
        let (leaf, between) = certificates.split_first().ok_or(Problem::Untrusted)?;
        let leaf = EndEntityCert::try_from(leaf).map_err(why)?;
        let name = ServerName::try_from(self.host).map_err(|_| Problem::Untrusted)?;
        leaf.verify_is_valid_for_subject_name(&name).map_err(why)?;
        let now = UnixTime::since_unix_epoch(core::time::Duration::from_secs(self.now));
        leaf.verify_for_usage(&IN_CERTIFICATES, self.roots, between, now, KeyUsage::server_auth(), None, None).map_err(why)?;
        Ok(())
    }

    fn certificate(&mut self, hash: [u8; 32], list: &CertificateRef) -> Result<(), Problem> {
        (self.proved, self.seen) = (false, None);
        let mut all: [CertificateDer; 16] = [const { CertificateDer::from_slice(&[]) }; 16];
        for (to, entry) in all.iter_mut().zip(&list.entries) {
            let CertificateEntryRef::X509(der) = entry else { return Err(Problem::Untrusted) };
            *to = CertificateDer::from_slice(der);
        }
        let all = &all[..list.entries.len()];
        self.chain(all)?;
        self.leaf.get_mut(..all[0].len()).ok_or(Problem::Untrusted)?.copy_from_slice(&all[0]);
        self.seen = Some((all[0].len(), hash));
        Ok(())
    }

    fn signature(&mut self, scheme: SignatureScheme, signature: &[u8]) -> Result<(), Problem> {
        let (len, hash) = self.seen.take().ok_or(Problem::Untrusted)?;
        let kind = in_handshake(scheme).ok_or(Problem::Untrusted)?;
        let mut message = [b' '; 64 + 34 + 32];
        message[64..98].copy_from_slice(b"TLS 1.3, server CertificateVerify\0");
        message[98..].copy_from_slice(&hash);
        let leaf = CertificateDer::from_slice(&self.leaf[..len]);
        EndEntityCert::try_from(&leaf).and_then(|c| c.verify_signature(kind, &message, signature)).map_err(why)?;
        self.proved = true;
        Ok(())
    }

    fn keep(&mut self, r: Result<(), Problem>) -> Result<(), TlsError> {
        r.map_err(|p| {
            self.problem = Some(p);
            TlsError::InvalidCertificate
        })
    }
}

fn why(e: Error) -> Problem {
    match e {
        Error::CertExpired { .. } | Error::CertNotValidYet { .. } => Problem::Date,
        _ => Problem::Untrusted,
    }
}

impl TlsVerifier<Aes128GcmSha256> for Trust<'_> {
    fn set_hostname_verification(&mut self, _: &str) -> Result<(), TlsError> {
        Ok(())
    }
    fn verify_certificate(&mut self, transcript: &Sha256, list: CertificateRef) -> Result<(), TlsError> {
        let r = self.certificate(transcript.clone().finalize().into(), &list);
        self.keep(r)
    }
    fn verify_signature(&mut self, v: CertificateVerifyRef) -> Result<(), TlsError> {
        let r = self.signature(v.signature_scheme, v.signature);
        self.keep(r)
    }
}

impl CryptoProvider for Trust<'_> {
    type CipherSuite = Aes128GcmSha256;
    type Signature = &'static [u8];
    fn rng(&mut self) -> impl CryptoRngCore {
        &mut self.rng
    }
    fn verifier(&mut self) -> Result<&mut impl TlsVerifier<Aes128GcmSha256>, TlsError> {
        Ok(self)
    }
}
