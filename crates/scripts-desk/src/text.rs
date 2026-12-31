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

/// Whether what was pasted has got into the field: `Some(true)` it has, `Some(false)` the field does not tell, `None` it has not
/// (yet). A field with a password tells at most whether it is empty (`was_filled`, `is_filled`).
pub fn pasted(copied: &str, before: Option<&str>, after: Option<&str>, was_filled: Option<bool>, is_filled: Option<bool>) -> Option<bool> {
    let Some(after) = after else {
        return match (was_filled, is_filled) {
            (Some(false), Some(true)) => Some(true),
            (_, Some(false)) => None,
            _ => Some(false),
        };
    };
    let changed = before != Some(after);
    // A picture, or a table: it is enough that something has changed.
    let there = !can_be_read_back(copied) || is_in(after, copied) || after.chars().count() >= 190_000;
    match (there, changed) {
        (true, true) => Some(true),
        // It was in it before too.
        (true, false) if !after.trim().is_empty() => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_pasted_has_to_get_there() {
        let field = |copied: &str, before: &str, after: &str| pasted(copied, Some(before), Some(after), None, None);
        assert_eq!(field("pasted űrlap", "", "pasted űrlap"), Some(true));
        assert_eq!(field("pasted űrlap", "", ""), None);
        assert_eq!(field("pasted űrlap", "old", "old"), None);
        assert_eq!(field("pasted űrlap", "old", "something else"), None);
        assert_eq!(field("old", "old", "old"), Some(false), "it was in it before too");
        assert_eq!(field("old", "old", "oldold"), Some(true));
        assert_eq!((field("", "a", "b"), field("", "", ""), field("a\tb", "", "a b")), (Some(true), None, Some(true)));
        // With a password: only whether there is anything in it.
        let secret = |was, is| pasted("made up", None, None, was, is);
        assert_eq!((secret(Some(false), Some(true)), secret(Some(false), Some(false)), secret(Some(true), Some(false))), (Some(true), None, None));
        assert_eq!((secret(Some(true), Some(true)), secret(None, None), secret(None, Some(true))), (Some(false), Some(false), Some(false)));
    }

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
