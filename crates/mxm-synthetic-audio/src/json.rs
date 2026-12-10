//! A small JSON writer for the sidecars: values in, text out, keys in the order given.

use std::fmt::Write;

#[derive(Clone, Debug)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl From<f64> for Json {
    fn from(value: f64) -> Self {
        Json::Num(value)
    }
}

impl From<usize> for Json {
    fn from(value: usize) -> Self {
        Json::Num(value as f64)
    }
}

impl From<i32> for Json {
    fn from(value: i32) -> Self {
        Json::Num(f64::from(value))
    }
}

impl From<bool> for Json {
    fn from(value: bool) -> Self {
        Json::Bool(value)
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Self {
        Json::Str(value.to_owned())
    }
}

impl From<String> for Json {
    fn from(value: String) -> Self {
        Json::Str(value)
    }
}

impl<T: Into<Json>> From<Vec<T>> for Json {
    fn from(values: Vec<T>) -> Self {
        Json::Arr(values.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(value: Option<T>) -> Self {
        value.map_or(Json::Null, Into::into)
    }
}

/// An object from `(key, value)` pairs.
pub fn obj<K: Into<String>>(pairs: Vec<(K, Json)>) -> Json {
    Json::Obj(pairs.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

impl Json {
    /// The object's pairs, for adding to; a non-object becomes an empty object first.
    pub fn push(&mut self, key: &str, value: impl Into<Json>) {
        if !matches!(self, Json::Obj(_)) {
            *self = Json::Obj(Vec::new());
        }
        if let Json::Obj(pairs) = self {
            pairs.push((key.to_owned(), value.into()));
        }
    }

    pub fn pretty(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, 0);
        out.push('\n');
        out
    }

    /// Short arrays of numbers stay on one line, so a sidecar stays readable.
    fn inline(&self) -> bool {
        match self {
            Json::Arr(values) => {
                values.len() <= 12
                    && values
                        .iter()
                        .all(|v| matches!(v, Json::Num(_) | Json::Str(_) | Json::Bool(_)))
            }
            Json::Obj(pairs) => pairs.is_empty(),
            _ => true,
        }
    }

    fn write(&self, out: &mut String, depth: usize) {
        let pad = |out: &mut String, depth: usize| {
            for _ in 0..depth {
                out.push_str("  ");
            }
        };
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Num(x) => number(out, *x),
            Json::Str(s) => string(out, s),
            Json::Arr(values) if self.inline() => {
                out.push('[');
                for (i, v) in values.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    v.write(out, depth);
                }
                out.push(']');
            }
            Json::Arr(values) => {
                out.push_str("[\n");
                for (i, v) in values.iter().enumerate() {
                    pad(out, depth + 1);
                    v.write(out, depth + 1);
                    if i + 1 < values.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                pad(out, depth);
                out.push(']');
            }
            Json::Obj(pairs) if pairs.is_empty() => out.push_str("{}"),
            Json::Obj(pairs) => {
                out.push_str("{\n");
                for (i, (k, v)) in pairs.iter().enumerate() {
                    pad(out, depth + 1);
                    string(out, k);
                    out.push_str(": ");
                    v.write(out, depth + 1);
                    if i + 1 < pairs.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                pad(out, depth);
                out.push('}');
            }
        }
    }
}

/// A number as JSON: non-finite ones are `null`, whole ones without a fraction, the rest rounded
/// to 6 significant decimals past the point (enough for seconds to the microsecond).
fn number(out: &mut String, x: f64) {
    if !x.is_finite() {
        out.push_str("null");
    } else if x == x.trunc() && x.abs() < 1e15 {
        let _ = write!(out, "{}", x as i64);
    } else {
        let text = format!("{x:.6}");
        let text = text.trim_end_matches('0').trim_end_matches('.');
        out.push_str(text);
    }
}

fn string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Reading: the case files are JSON written by hand, so the reader says where it stopped.
impl Json {
    /// `text` parsed, or where and why it isn't JSON.
    pub fn parse(text: &str) -> Result<Json, String> {
        let mut reader = Reader {
            bytes: text.as_bytes(),
            at: 0,
        };
        let value = reader.value()?;
        reader.space();
        if reader.at < reader.bytes.len() {
            return Err(reader.error("text after the value"));
        }
        Ok(value)
    }

    /// The value at `key` of an object.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => pairs.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The value at a dotted path of keys and array indices (`lines.0.notes.1.length`).
    pub fn at_path(&self, path: &str) -> Option<&Json> {
        path.split('.').try_fold(self, |value, part| match value {
            Json::Arr(items) => part.parse::<usize>().ok().and_then(|i| items.get(i)),
            _ => value.get(part),
        })
    }

    /// Sets the value at a dotted path, making the objects on the way.
    pub fn set_path(&mut self, path: &str, new: Json) -> Result<(), String> {
        let (head, rest) = match path.split_once('.') {
            Some((head, rest)) => (head, Some(rest)),
            None => (path, None),
        };
        let slot = match self {
            Json::Arr(items) => {
                let i: usize = head
                    .parse()
                    .map_err(|_| format!("{head:?} indexes an array"))?;
                items
                    .get_mut(i)
                    .ok_or_else(|| format!("no item {i} in the array"))?
            }
            _ => {
                if !matches!(self, Json::Obj(_)) {
                    *self = Json::Obj(Vec::new());
                }
                let Json::Obj(pairs) = self else {
                    unreachable!()
                };
                if let Some(at) = pairs.iter().position(|(k, _)| k == head) {
                    &mut pairs[at].1
                } else {
                    pairs.push((head.to_owned(), Json::Null));
                    &mut pairs.last_mut().expect("just pushed").1
                }
            }
        };
        match rest {
            Some(rest) => slot.set_path(rest, new),
            None => {
                *slot = new;
                Ok(())
            }
        }
    }

    /// `patch` laid over `self`: objects merge key by key, null leaves the value, anything else
    /// replaces it.
    pub fn merged(&self, patch: &Json) -> Json {
        match (self, patch) {
            (Json::Obj(base), Json::Obj(over)) => {
                let mut pairs = base.clone();
                for (k, v) in over {
                    if let Some(at) = pairs.iter().position(|(key, _)| key == k) {
                        pairs[at].1 = pairs[at].1.merged(v);
                    } else {
                        pairs.push((k.clone(), v.clone()));
                    }
                }
                Json::Obj(pairs)
            }
            // A missing patch leaves the value as it is (a note with no source of its own keeps
            // its line's).
            (base, Json::Null) => base.clone(),
            (_, patch) => patch.clone(),
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Num(x) => Some(*x),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> &[Json] {
        match self {
            Json::Arr(items) => items,
            _ => &[],
        }
    }

    pub fn pairs(&self) -> &[(String, Json)] {
        match self {
            Json::Obj(pairs) => pairs,
            _ => &[],
        }
    }

    /// One line, for a slug's suffix or a listing: numbers as written, strings bare.
    pub fn compact(&self) -> String {
        match self {
            Json::Str(s) => s.clone(),
            other => {
                let mut out = String::new();
                other.write(&mut out, 0);
                out.split_whitespace().collect::<Vec<_>>().join(" ")
            }
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn error(&self, what: &str) -> String {
        let line = self.bytes[..self.at]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
            + 1;
        format!("line {line}: {what}")
    }

    fn space(&mut self) {
        while self.at < self.bytes.len() {
            match self.bytes[self.at] {
                b' ' | b'\t' | b'\n' | b'\r' => self.at += 1,
                _ => break,
            }
        }
    }

    fn eat(&mut self, byte: u8) -> Result<(), String> {
        self.space();
        if self.bytes.get(self.at) == Some(&byte) {
            self.at += 1;
            Ok(())
        } else {
            Err(self.error(&format!("expected {:?}", byte as char)))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.space();
        match self.bytes.get(self.at) {
            Some(b'{') => {
                self.at += 1;
                let mut pairs = Vec::new();
                self.space();
                if self.bytes.get(self.at) == Some(&b'}') {
                    self.at += 1;
                    return Ok(Json::Obj(pairs));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    self.eat(b':')?;
                    pairs.push((key, self.value()?));
                    self.space();
                    match self.bytes.get(self.at) {
                        Some(b',') => self.at += 1,
                        Some(b'}') => {
                            self.at += 1;
                            return Ok(Json::Obj(pairs));
                        }
                        _ => return Err(self.error("expected ',' or '}'")),
                    }
                }
            }
            Some(b'[') => {
                self.at += 1;
                let mut items = Vec::new();
                self.space();
                if self.bytes.get(self.at) == Some(&b']') {
                    self.at += 1;
                    return Ok(Json::Arr(items));
                }
                loop {
                    items.push(self.value()?);
                    self.space();
                    match self.bytes.get(self.at) {
                        Some(b',') => self.at += 1,
                        Some(b']') => {
                            self.at += 1;
                            return Ok(Json::Arr(items));
                        }
                        _ => return Err(self.error("expected ',' or ']'")),
                    }
                }
            }
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b't') => self.word("true", Json::Bool(true)),
            Some(b'f') => self.word("false", Json::Bool(false)),
            Some(b'n') => self.word("null", Json::Null),
            Some(_) => self.number(),
            None => Err(self.error("the text ends where a value should be")),
        }
    }

    fn word(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(value)
        } else {
            Err(self.error("not a value"))
        }
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.at;
        while self.at < self.bytes.len()
            && matches!(
                self.bytes[self.at],
                b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
            )
        {
            self.at += 1;
        }
        std::str::from_utf8(&self.bytes[start..self.at])
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
            .map(Json::Num)
            .ok_or_else(|| self.error("not a value"))
    }

    fn string(&mut self) -> Result<String, String> {
        if self.bytes.get(self.at) != Some(&b'"') {
            return Err(self.error("expected a string"));
        }
        self.at += 1;
        let mut out = Vec::new();
        while let Some(&b) = self.bytes.get(self.at) {
            self.at += 1;
            match b {
                b'"' => return String::from_utf8(out).map_err(|_| self.error("not UTF-8")),
                b'\\' => {
                    let escaped = *self
                        .bytes
                        .get(self.at)
                        .ok_or_else(|| self.error("the text ends in an escape"))?;
                    self.at += 1;
                    match escaped {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'u' => {
                            let hex = std::str::from_utf8(
                                self.bytes.get(self.at..self.at + 4).unwrap_or(&[]),
                            )
                            .ok()
                            .and_then(|h| u32::from_str_radix(h, 16).ok())
                            .and_then(char::from_u32)
                            .ok_or_else(|| self.error("a bad \\u escape"))?;
                            self.at += 4;
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(hex.encode_utf8(&mut buf).as_bytes());
                        }
                        other => out.push(other),
                    }
                }
                other => out.push(other),
            }
        }
        Err(self.error("a string is not closed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_writes_and_says_where_it_stops() {
        let text = r#"{"a": 1.5, "b": [1, -2e3, true, null], "c": {"d": "x\"yé"}}"#;
        let value = Json::parse(text).unwrap();
        assert_eq!(value.at_path("b.1").and_then(Json::as_f64), Some(-2000.0));
        assert_eq!(value.at_path("c.d").and_then(Json::as_str), Some("x\"yé"));
        assert_eq!(
            Json::parse(&value.pretty()).unwrap().pretty(),
            value.pretty()
        );
        assert!(
            Json::parse("{\n\"a\": }")
                .unwrap_err()
                .starts_with("line 2")
        );
    }

    #[test]
    fn a_patch_merges_objects_and_replaces_the_rest() {
        let base = Json::parse(r#"{"a": {"x": 1, "y": 2}, "b": [1]}"#).unwrap();
        let patch = Json::parse(r#"{"a": {"y": 3}, "b": [2, 3]}"#).unwrap();
        let mut merged = base.merged(&patch);
        assert_eq!(merged.at_path("a.x").and_then(Json::as_f64), Some(1.0));
        assert_eq!(merged.at_path("a.y").and_then(Json::as_f64), Some(3.0));
        assert_eq!(merged.at_path("b").map(|b| b.as_arr().len()), Some(2));
        merged.set_path("b.1", Json::Num(9.0)).unwrap();
        merged.set_path("c.d", Json::Num(4.0)).unwrap();
        assert_eq!(merged.at_path("b.1").and_then(Json::as_f64), Some(9.0));
        assert_eq!(merged.at_path("c.d").and_then(Json::as_f64), Some(4.0));
    }

    #[test]
    fn writes_nested_values() {
        let value = obj(vec![
            ("a", Json::from(1.5)),
            ("b", Json::from(vec![1.0, 2.0])),
            ("c", obj(vec![("d", Json::from("x\"y"))])),
            ("e", Json::Num(f64::NAN)),
        ]);
        assert_eq!(
            value.pretty(),
            "{\n  \"a\": 1.5,\n  \"b\": [1, 2],\n  \"c\": {\n    \"d\": \"x\\\"y\"\n  },\n  \"e\": null\n}\n"
        );
    }
}
