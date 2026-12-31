//! What goes to Drive is encrypted on the computer. The key is made here at random; the user takes it to the other
//! computers as a code of 28 letters and digits, and it never goes to Drive.
//!
//! - The code: 128 random bits and 12 bits that show a mistyped one.
//! - Each file: its own key, by HKDF-SHA256 out of the code's bits and 32 new random bytes.
//! - The content: ChaCha20-Poly1305. The file's own key is used once, so the nonce can be zero.

use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305};
use ring::hkdf::{KeyType, Prk, Salt, HKDF_SHA256};
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const FORMAT: u64 = 2;
/// Without letters that look like a digit or like each other.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// The length of what is encrypted is a multiple of this, so it tells little.
const BLOCK: usize = 4096;

#[derive(Clone, PartialEq, Eq)]
pub struct Key([u8; 16]);

/// It gets into no log.
impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key")
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(s: &str) -> Option<Vec<u8>> {
    (s.len() % 2 == 0 && s.is_ascii()).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect())?
}

fn check(bits: &[u8]) -> u16 {
    let h = Sha256::digest([b"perecix-scripts code", bits].concat());
    u16::from_be_bytes([h[0], h[1]]) >> 4
}

struct Len(usize);
impl KeyType for Len {
    fn len(&self) -> usize {
        self.0
    }
}

impl Key {
    pub fn random() -> Key {
        let mut b = [0; 16];
        SystemRandom::new().fill(&mut b).expect("the system gives random numbers");
        Key(b)
    }

    /// `ABCD-EFGH-…`, seven groups of four.
    pub fn code(&self) -> String {
        let all = (u128::from_be_bytes(self.0), check(&self.0));
        let mut s = String::new();
        for i in 0..28 {
            // The 140 bits from the left, five at a time.
            let n = (0..5).fold(0, |n, j| {
                let at = i * 5 + j;
                let bit = if at < 128 { (all.0 >> (127 - at)) as usize & 1 } else { (all.1 >> (139 - at)) as usize & 1 };
                n << 1 | bit
            });
            if i > 0 && i % 4 == 0 {
                s.push('-');
            }
            s.push(LETTERS[n] as char);
        }
        s
    }

    /// As the user has typed it. `None`: it is mistyped.
    pub fn of_code(code: &str) -> Option<Key> {
        let (mut bits, mut last, mut n) = (0u128, 0u16, 0);
        for c in code.chars().filter(|c| c.is_alphanumeric()) {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            let v = LETTERS.iter().position(|l| *l as char == c)?;
            for j in (0..5).rev() {
                let bit = v >> j & 1;
                if n < 128 { bits = bits << 1 | bit as u128 } else { last = last << 1 | bit as u16 }
                n += 1;
            }
            if n > 140 {
                return None;
            }
        }
        let k = Key(bits.to_be_bytes());
        (n == 140 && last == check(&k.0)).then_some(k)
    }

    fn derive(&self, salt: &[u8], what: &[u8]) -> Prk {
        Salt::new(HKDF_SHA256, &[b"perecix-scripts drive ", what, salt].concat()).extract(&self.0)
    }

    /// Tells the keys apart without telling anything about them.
    pub fn id(&self) -> String {
        let mut b = [0; 8];
        self.derive(b"", b"id").expand(&[b"id"], Len(8)).and_then(|o| o.fill(&mut b)).expect("a short output");
        hex(&b)
    }

    fn cipher(&self, salt: &[u8]) -> LessSafeKey {
        LessSafeKey::new(UnboundKey::from(self.derive(salt, b"content").expand(&[b"content"], &CHACHA20_POLY1305).expect("the length of a key")))
    }

    /// The whole file as it goes to Drive.
    pub fn seal(&self, plain: &[u8]) -> Vec<u8> {
        let mut salt = [0; 32];
        SystemRandom::new().fill(&mut salt).expect("the system gives random numbers");
        let mut data = plain.to_vec();
        // JSON does not mind the spaces after it.
        data.resize(data.len().next_multiple_of(BLOCK), b' ');
        let id = self.id();
        self.cipher(&salt).seal_in_place_append_tag(Nonce::assume_unique_for_key([0; 12]), Aad::from(about(&id)), &mut data).expect("not too long");
        json!({ "format": FORMAT, "key": id, "salt": hex(&salt), "data": hex(&data) }).to_string().into_bytes()
    }

    fn open(&self, file: &Value) -> Option<Vec<u8>> {
        let (salt, mut data) = (unhex(file["salt"].as_str()?)?, unhex(file["data"].as_str()?)?);
        let n = self.cipher(&salt).open_in_place(Nonce::assume_unique_for_key([0; 12]), Aad::from(about(&self.id())), &mut data).ok()?.len();
        data.truncate(n);
        Some(data)
    }
}

fn about(id: &str) -> Vec<u8> {
    format!("perecix-scripts {FORMAT} {id}").into_bytes()
}

/// What a file on Drive is.
#[derive(Debug, PartialEq)]
pub enum File {
    /// Not encrypted: 0.2.0 wrote it.
    Plain,
    Open(Vec<u8>),
    /// Encrypted with another key, or there is none here.
    Closed,
    /// Written by a newer version, or damaged.
    Unknown,
}

pub fn read(bytes: &[u8], key: Option<&Key>) -> File {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else { return File::Unknown };
    match (v["format"].as_u64(), v["key"].as_str(), key) {
        (Some(1), ..) => File::Plain,
        (Some(FORMAT), Some(id), Some(k)) if id == k.id() => k.open(&v).map_or(File::Unknown, File::Open),
        (Some(FORMAT), Some(_), _) => File::Closed,
        _ => File::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_gives_the_key_back() {
        for k in [Key([0; 16]), Key([255; 16]), Key::random(), Key::random()] {
            let c = k.code();
            assert_eq!((c.len(), c.split('-').count()), (34, 7));
            assert!(Key::of_code(&c) == Some(k.clone()));
            assert!(Key::of_code(&format!(" {} ", c.to_lowercase().replace('-', " ").replace('0', "o").replace('1', "l"))) == Some(k));
        }
        assert!(Key::random() != Key::random());
    }

    #[test]
    fn a_mistyped_code_is_noticed() {
        let c = Key([7; 16]).code();
        assert!(["", "ABCD", "é", &c[1..], &format!("{c}0"), &c.replace('-', "?U")].iter().all(|b| Key::of_code(b).is_none()));
        // Every single wrong letter, but for the few that 12 bits can't tell.
        let mut missed = 0;
        for i in (0..c.len()).filter(|i| c.as_bytes()[*i] != b'-') {
            for l in LETTERS.iter().filter(|l| **l != c.as_bytes()[i]) {
                let mut w = c.clone().into_bytes();
                w[i] = *l;
                missed += Key::of_code(std::str::from_utf8(&w).unwrap()).is_some() as u32;
            }
        }
        assert!(missed < 5, "{missed}");
    }

    #[test]
    fn only_the_key_opens_it() {
        let (k, text) = (Key::random(), br#"{"name":"Secret plan"}"#);
        let f = k.seal(text);
        assert!(!String::from_utf8_lossy(&f).contains("Secret"));
        let File::Open(o) = read(&f, Some(&k)) else { panic!() };
        assert_eq!((o.trim_ascii(), o.len()), (&text[..], BLOCK));
        assert_ne!(k.seal(text), f, "each file has its own key");
        assert_eq!(k.seal(&[b'a'; 3000]).len(), f.len(), "its length tells little");
        assert_eq!((read(&f, None), read(&f, Some(&Key::random()))), (File::Closed, File::Closed));
        // Changed on Drive.
        let mut v: Value = serde_json::from_slice(&f).unwrap();
        let d = v["data"].as_str().unwrap().to_string();
        for bad in [format!("{}{}", if d.starts_with('0') { '1' } else { '0' }, &d[1..]), d[2..].into(), String::new(), "x".into(), "é".into()] {
            v["data"] = json!(bad);
            assert_eq!(read(v.to_string().as_bytes(), Some(&k)), File::Unknown);
        }
    }

    #[test]
    fn the_form_of_the_file_stays() {
        // Made by this code once: what is on Drive must be read by every later version too.
        let k = Key::of_code(CODE).unwrap();
        assert_eq!(k.id(), ID);
        let File::Open(o) = read(FILE.as_bytes(), Some(&k)) else { panic!() };
        assert_eq!(o, b"{\"a\":1}");
    }
    const CODE: &str = "6FYB-56YA-73K2-EXY4-K7JC-XEAM-7EC2";
    const ID: &str = "dd6a758423d76822";
    const FILE: &str = r#"{"format":2,"key":"dd6a758423d76822","salt":"0505050505050505050505050505050505050505050505050505050505050505","data":"921f6bf77cd5ae23c44208f096be847acbcb55a17c2a4e"}"#;
}
