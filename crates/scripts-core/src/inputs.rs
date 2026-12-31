//! The inputs of a script, checked by its JSON Schema (2020-12). The form, the AI and this check use the same one.

use serde_json::Value;

/// What is wrong with an input: where, and what.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Wrong {
    /// Such as `/release/version`; empty for the whole.
    pub at: String,
    pub text: String,
}

/// `$ref` only inside the file: nothing is loaded from the net or from another file.
fn only_inside(v: &Value) -> Result<(), String> {
    match v {
        Value::Object(o) => {
            for (k, v) in o {
                if ["$ref", "$dynamicRef"].contains(&k.as_str()) && v.as_str().is_some_and(|r| !r.starts_with('#')) {
                    return Err(format!("$ref can only point inside the file: {}", v.as_str().unwrap_or_default()));
                }
                only_inside(v)?;
            }
            Ok(())
        }
        Value::Array(a) => a.iter().try_for_each(only_inside),
        _ => Ok(()),
    }
}

pub fn schema(text: &str) -> Result<Option<Value>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if v.get("type").and_then(Value::as_str) != Some("object") {
        return Err(r#"the schema of the inputs has to begin with "type": "object""#.into());
    }
    only_inside(&v)?;
    jsonschema::draft202012::options().should_validate_formats(true).build(&v).map_err(|e| e.to_string())?;
    Ok(Some(v))
}

/// Checks the inputs; with no schema there can be none.
pub fn check(schema_text: &str, inputs: &Value) -> Result<(), Vec<Wrong>> {
    let all = |text: String| vec![Wrong { at: String::new(), text }];
    let Some(s) = schema(schema_text).map_err(all)? else {
        return if inputs.as_object().is_some_and(|o| o.is_empty()) || inputs.is_null() { Ok(()) } else { Err(all("this script has no inputs".into())) };
    };
    let v = jsonschema::draft202012::options().should_validate_formats(true).build(&s).map_err(|e| all(e.to_string()))?;
    let wrong: Vec<Wrong> = v.iter_errors(inputs).map(|e| Wrong { at: e.instance_path().to_string(), text: e.to_string() }).collect();
    if wrong.is_empty() { Ok(()) } else { Err(wrong) }
}

/// The Safe entries chosen in the inputs (`"format": "safe-entry"`). They have to be among those the user has approved for it.
pub fn safe_entries(schema_text: &str, inputs: &Value) -> Vec<String> {
    fn walk(s: &Value, v: &Value, out: &mut Vec<String>) {
        if s.get("format").and_then(Value::as_str) == Some("safe-entry") {
            out.extend(v.as_str().map(String::from));
        }
        for (k, p) in s.get("properties").and_then(Value::as_object).into_iter().flatten() {
            if let Some(v) = v.get(k) {
                walk(p, v, out);
            }
        }
    }
    let mut out = Vec::new();
    if let Ok(Some(s)) = schema(schema_text) {
        walk(&s, inputs, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const S: &str = r##"{ "type": "object", "required": ["version", "kind"], "additionalProperties": false,
      "properties": {
        "version": { "type": "string", "pattern": "^\\d+\\." }, "date": { "type": "string", "format": "date" },
        "desktop": { "type": "string", "format": "safe-entry" },
        "kind": { "oneOf": [{ "$ref": "#/$defs/normal" }, { "$ref": "#/$defs/hotfix" }] } },
      "$defs": { "normal": { "type": "object", "required": ["type"], "properties": { "type": { "const": "normal" } } },
        "hotfix": { "type": "object", "required": ["type", "issue"], "properties": { "type": { "const": "hotfix" }, "issue": { "type": "string" } } } } }"##;

    #[test]
    fn inputs_are_checked() {
        assert_eq!(check(S, &json!({ "version": "2.4", "date": "2027-01-08", "kind": { "type": "normal" } })), Ok(()));
        let at = |v: Value| check(S, &v).unwrap_err().into_iter().map(|w| w.at).collect::<Vec<_>>();
        assert_eq!(at(json!({ "version": "x", "kind": { "type": "normal" } })), ["/version"]);
        assert_eq!(at(json!({ "version": "1.0", "date": "tomorrow", "kind": { "type": "hotfix", "issue": "A-1" } })), ["/date"]);
        assert_eq!(at(json!({ "version": "1.0", "kind": { "type": "hotfix" } })), ["/kind"]);
        assert!(check(S, &json!({ "version": "1.0" })).is_err());
        assert!(check(S, &json!({ "version": "1.0", "kind": { "type": "normal" }, "more": 1 })).is_err());
    }

    #[test]
    fn no_schema_no_inputs() {
        assert!(check("", &json!({})).is_ok() && check("", &Value::Null).is_ok());
        assert!(check("", &json!({ "a": 1 })).is_err());
    }

    #[test]
    fn nothing_comes_from_outside() {
        for r in ["https://bad.hu/a.json", "file:///c:/a.json", "other.json"] {
            assert!(schema(&json!({ "type": "object", "properties": { "a": { "$ref": r } } }).to_string()).is_err(), "{r}");
        }
        assert!(schema("[]").is_err() && schema("{").is_err());
        assert!(schema(r#"{"type":"object","properties":{"a":{"type":"nothing"}}}"#).is_err());
    }

    #[test]
    fn chosen_entries() {
        assert_eq!(safe_entries(S, &json!({ "desktop": "Remote", "version": "1." })), ["Remote"]);
    }
}
