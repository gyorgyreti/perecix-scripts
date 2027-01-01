//! What a script has read from the Safe is taken out of everything it says: its log, its results, its errors. An AI reads those.
//!
//! It finds the secret itself and its usual writings. A script that changes it on purpose, letter by letter, is not caught: that
//! is what the user looks at when they approve a script.

use serde_json::Value;

const DOTS: &str = "•••";
/// Shorter than this would take out half of every text.
const SHORTEST: usize = 4;

#[derive(Default)]
pub struct Mask(Vec<String>, Vec<String>);

impl Mask {
    /// The names of the entries the script has in its `uses`. They are no secret, so a short value (a user name) that is also a
    /// part of such a name does not hide which entry is meant.
    pub fn naming(entries: impl IntoIterator<Item = String>) -> Self {
        Self(Vec::new(), entries.into_iter().filter(|e| !e.is_empty()).collect())
    }

    pub fn add(&mut self, secret: &str) {
        let whole = secret.trim();
        let mut all = vec![secret.to_string(), whole.to_string()];
        // A key has many lines, and each of them would be a line of the log.
        all.extend(whole.lines().map(|l| l.trim().to_string()).filter(|l| l.chars().count() >= 8));
        for s in [secret, whole] {
            all.extend([in_json(s), in_json(s).replace('/', "\\/"), ascii_json(s), in_python(s), url(s, false), url(s, true), base64(s.as_bytes(), false), base64(s.as_bytes(), true), hex(s.as_bytes())]);
        }
        for s in all {
            if s.chars().count() >= SHORTEST && !self.0.contains(&s) {
                self.0.push(s);
            }
        }
        // The longest first: what is a part of another would leave the rest of it there.
        self.0.sort_by_key(|s| std::cmp::Reverse(s.len()));
    }

    pub fn text(&self, t: &str) -> String {
        let mut out = t.to_string();
        for s in &self.0 {
            if !out.contains(s.as_str()) {
                continue;
            }
            // Only what is longer than the secret: a name that is the secret itself is taken out.
            let names: Vec<_> = self.1.iter().filter(|n| n.len() > s.len()).flat_map(|n| out.match_indices(n.as_str()).map(|(i, n)| i..i + n.len())).collect();
            let (mut new, mut from) = (String::new(), 0);
            for (i, _) in out.match_indices(s.as_str()) {
                if !names.iter().any(|n| n.start <= i && i + s.len() <= n.end) {
                    new.push_str(&out[from..i]);
                    new.push_str(DOTS);
                    from = i + s.len();
                }
            }
            new.push_str(&out[from..]);
            out = new;
        }
        out
    }

    /// Everything in it, the names too.
    pub fn value(&self, v: Value) -> Value {
        if self.0.is_empty() {
            return v;
        }
        match v {
            Value::String(s) => self.text(&s).into(),
            Value::Array(a) => a.into_iter().map(|v| self.value(v)).collect(),
            Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (self.text(&k), self.value(v))).collect()),
            // A password may be a number.
            Value::Number(n) => {
                let s = n.to_string();
                if s.len() >= 6 && self.0.contains(&s) { DOTS.into() } else { Value::Number(n) }
            }
            v => v,
        }
    }
}

fn in_json(s: &str) -> String {
    let q = Value::from(s).to_string();
    q[1..q.len() - 1].to_string()
}
/// As Python writes JSON: only with ASCII letters.
fn ascii_json(s: &str) -> String {
    let mut out = String::new();
    for c in in_json(s).chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            c.encode_utf16(&mut [0; 2]).iter().for_each(|u| out.push_str(&format!("\\u{u:04x}")));
        }
    }
    out
}
/// As Python shows a text inside a list, or in an error.
fn in_python(s: &str) -> String {
    let quote = s.contains('\'') && s.contains('"');
    s.chars()
        .map(|c| match c {
            '\\' => "\\\\".into(),
            '\n' => "\\n".into(),
            '\r' => "\\r".into(),
            '\t' => "\\t".into(),
            '\'' if quote => "\\'".into(),
            c => c.to_string(),
        })
        .collect()
}
fn url(s: &str, form: bool) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b' ' if form => out.push('+'),
            b if b.is_ascii_alphanumeric() || b"-._~".contains(&b) => out.push(b as char),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
/// Without the signs that fill it up at the end.
fn base64(b: &[u8], for_url: bool) -> String {
    let set: &[u8] = if for_url { b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_" } else { b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/" };
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..=c.len() {
            out.push(set[(n >> (18 - 6 * i)) as usize & 63] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_secret_is_found_in_its_usual_writings() {
        let mut m = Mask::default();
        m.add("p\"á ss/1'\n");
        for s in ["p\"á ss/1'", r#"{"a": "p\"á ss/1'"}"#, r#"p\"\u00e1 ss/1'"#, r#"p"á ss/1\'"#, "p%22%C3%A1%20ss%2F1%27", "p%22%C3%A1+ss%2F1%27", "cCLDoSBzcy8xJw==", "7022c3a12073732f3127"] {
            let t = m.text(&format!("before {s} after"));
            assert!(t.starts_with("before ") && t.contains(DOTS) && !t.contains("ss"), "{s}: {t}");
        }
        assert_eq!(m.text("nothing here"), "nothing here");
    }

    #[test]
    fn the_name_of_an_entry_stays() {
        let mut m = Mask::naming(["Sample token".to_string(), "Whole".into()]);
        m.add("Sample");
        m.add("Whole");
        m.add("Sample token 123");
        assert_eq!(m.text("nothing in Sample token, Sample"), "nothing in Sample token, •••");
        assert_eq!(m.text("Sample token 123, Whole"), "•••, •••");
    }

    #[test]
    fn base64_is_the_usual_one() {
        assert_eq!((base64(b"hello", false).as_str(), base64(b"hell", false).as_str(), base64(b"hel", false).as_str()), ("aGVsbG8", "aGVsbA", "aGVs"));
        assert_eq!((base64(&[251, 255], false).as_str(), base64(&[251, 255], true).as_str()), ("+/8", "-_8"));
    }

    #[test]
    fn values_and_lines() {
        let mut m = Mask::default();
        m.add("-----BEGIN KEY-----\nabcdefghij\nklmnopqrst\n-----END KEY-----");
        m.add("12345678");
        m.add("abc");
        assert_eq!(m.value(json!({ "abcdefghij": ["x klmnopqrst y", 12345678, 5, true, "abc"] })), json!({ "•••": ["x ••• y", "•••", 5, true, "abc"] }));
    }
}
