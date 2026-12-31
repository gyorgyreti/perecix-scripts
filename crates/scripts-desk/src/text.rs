//! Comparing what people see: names, and what was typed.

/// Names as people see them: `&Save:` is `save`.
pub fn plain(s: &str) -> String {
    s.replace('&', "").trim().trim_end_matches([':', '…', '.']).split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Whether a text can be expected to be found in the field after it has been typed.
pub fn can_be_read_back(t: &str) -> bool {
    !t.trim().is_empty() && !t.contains('\t')
}

/// Whether the text is in the field. The field may have put spaces or marks into it, such as those of a phone number.
pub fn is_in(field: &str, t: &str) -> bool {
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let lines = |s: &str| s.replace("\r\n", "\n").replace('\r', "\n").replace('\u{a0}', " ");
    let (a, b) = (plain(field), plain(t));
    lines(field).contains(lines(t).trim_end()) || !b.is_empty() && a.contains(&b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(plain(" &Save  as… "), "save as");
        assert_eq!(plain("Jelszó:"), "jelszó");
    }

    #[test]
    fn what_was_typed_is_found() {
        assert!(is_in("Első\rÁrvíztűrő 12.\r", "Első\nÁrvíztűrő 12.\n"));
        assert!(is_in("+36 (1) 234-5678", "+3612345678"));
        assert!(is_in("régi szöveg új", "új"));
        assert!(is_in("a = {b};", "= {b};"));
        assert!(!is_in("Szia\rttttttttttttttt\r", "Szia George!\n"));
        assert!(!is_in("", "a"));
        assert!(!is_in("...", "+++"));
        assert!(!can_be_read_back("név\tjelszó") && !can_be_read_back("\n") && can_be_read_back("a\n"));
    }
}
