//! What the Python tools did implicitly, made explicit so the output stays
//! byte for byte the same: `json.dumps`, float `repr` and `round`, `str()` of
//! a JSON value, truthiness, and arithmetic that keeps an int an int.

use serde_json::{Map, Number, Value};
use std::fmt::Write;

/// `json.dumps(v, sort_keys=True, separators=(",", ":"), ensure_ascii=False)`.
pub fn dumps(v: &Value) -> Vec<u8> {
    let mut out = String::new();
    write_value(&mut out, v, true, None, 0, false);
    out.into_bytes()
}

/// `json.dumps(v, indent=2, sort_keys=sort_keys)` (ASCII only, as Python's default).
pub fn dumps_pretty(v: &Value, sort_keys: bool) -> String {
    let mut out = String::new();
    write_value(&mut out, v, sort_keys, Some(2), 0, true);
    out
}

fn newline(out: &mut String, indent: Option<usize>, level: usize) {
    if let Some(n) = indent {
        out.push('\n');
        out.extend(std::iter::repeat_n(' ', n * level));
    }
}

fn write_value(out: &mut String, v: &Value, sort: bool, indent: Option<usize>, level: usize, ascii: bool) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&number_json(n)),
        Value::String(s) => write_str(out, s, ascii),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, indent, level + 1);
                write_value(out, x, sort, indent, level + 1, ascii);
            }
            newline(out, indent, level);
            out.push(']');
        }
        Value::Object(m) => {
            if m.is_empty() {
                out.push_str("{}");
                return;
            }
            let mut items: Vec<(&String, &Value)> = m.iter().collect();
            if sort {
                items.sort_by(|a, b| a.0.cmp(b.0));
            }
            out.push('{');
            for (i, (k, x)) in items.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, indent, level + 1);
                write_str(out, k, ascii);
                out.push_str(if indent.is_some() { ": " } else { ":" });
                write_value(out, x, sort, indent, level + 1, ascii);
            }
            newline(out, indent, level);
            out.push('}');
        }
    }
}

fn write_str(out: &mut String, s: &str, ascii: bool) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (ascii && !(' '..='~').contains(&c)) => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn number_json(n: &Number) -> String {
    if let Some(i) = n.as_i64() {
        i.to_string()
    } else if let Some(u) = n.as_u64() {
        u.to_string()
    } else {
        let f = n.as_f64().unwrap_or(f64::NAN);
        if f.is_nan() {
            "NaN".into()
        } else if f.is_infinite() {
            if f > 0.0 { "Infinity".into() } else { "-Infinity".into() }
        } else {
            float_repr(f)
        }
    }
}

/// Python's `repr(float)`: the shortest digits that round-trip, in fixed
/// notation unless the exponent is below -4 or above 15.
pub fn float_repr(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let sign = if f.is_sign_negative() { "-" } else { "" };
    if f == 0.0 {
        return format!("{sign}0.0");
    }
    let e = format!("{:e}", f.abs());
    let (mant, exp) = e.split_once('e').expect("{:e} has an exponent");
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let decpt = exp.parse::<i32>().expect("{:e} exponent") + 1;
    if decpt <= -4 || decpt > 16 {
        let m = if digits.len() > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits };
        let x = decpt - 1;
        format!("{sign}{m}e{}{:02}", if x < 0 { '-' } else { '+' }, x.abs())
    } else if decpt <= 0 {
        format!("{sign}0.{}{digits}", "0".repeat((-decpt) as usize))
    } else if decpt as usize >= digits.len() {
        format!("{sign}{digits}{}.0", "0".repeat(decpt as usize - digits.len()))
    } else {
        let (a, b) = digits.split_at(decpt as usize);
        format!("{sign}{a}.{b}")
    }
}

/// Python's `round(x, ndigits)` for a float: half to even, on the exact binary value.
pub fn round_f(x: f64, ndigits: usize) -> f64 {
    if !x.is_finite() {
        return x;
    }
    format!("{x:.ndigits$}").parse().expect("a formatted float parses")
}

/// A JSON number as Python holds it: an int stays an int through `+`, `sum`
/// and `round`, and anything else is a float.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Num {
    Int(i128),
    Float(f64),
}

impl Num {
    /// `_num`: a number (never a bool), else None.
    pub fn of(v: &Value) -> Option<Num> {
        match v {
            Value::Number(n) => Some(if let Some(i) = n.as_i64() {
                Num::Int(i as i128)
            } else if let Some(u) = n.as_u64() {
                Num::Int(u as i128)
            } else {
                Num::Float(n.as_f64().unwrap_or(f64::NAN))
            }),
            _ => None,
        }
    }

    pub fn f(self) -> f64 {
        match self {
            Num::Int(i) => i as f64,
            Num::Float(f) => f,
        }
    }

    /// `round(x, ndigits)`: an int is returned as it is.
    pub fn round(self, ndigits: usize) -> Num {
        match self {
            Num::Int(_) => self,
            Num::Float(f) => Num::Float(round_f(f, ndigits)),
        }
    }

    pub fn value(self) -> Value {
        match self {
            Num::Int(i) => {
                if let Ok(x) = i64::try_from(i) {
                    Value::from(x)
                } else if let Ok(x) = u64::try_from(i) {
                    Value::from(x)
                } else {
                    float_value(i as f64)
                }
            }
            Num::Float(f) => float_value(f),
        }
    }

    /// `str(x)`.
    pub fn py_str(self) -> String {
        match self {
            Num::Int(i) => i.to_string(),
            Num::Float(f) => float_repr(f),
        }
    }
}

impl std::ops::Add for Num {
    type Output = Num;

    fn add(self, o: Num) -> Num {
        match (self, o) {
            (Num::Int(a), Num::Int(b)) => Num::Int(a + b),
            _ => Num::Float(self.f() + o.f()),
        }
    }
}

/// `sum(xs)` as CPython 3.12+ adds: ints exactly, then from the first float
/// on, floats with Neumaier's compensation (ints after it plainly).
pub fn sum(xs: impl IntoIterator<Item = Num>) -> Num {
    let mut xs = xs.into_iter();
    let mut i: i128 = 0;
    let mut f = loop {
        match xs.next() {
            None => return Num::Int(i),
            Some(Num::Int(x)) => i += x,
            Some(Num::Float(x)) => break i as f64 + x,
        }
    };
    let mut c = 0.0f64;
    for x in xs {
        match x {
            Num::Float(x) => {
                let t = f + x;
                if f.abs() >= x.abs() {
                    c += (f - t) + x;
                } else {
                    c += (x - t) + f;
                }
                f = t;
            }
            Num::Int(x) => f += x as f64,
        }
    }
    if c != 0.0 && c.is_finite() {
        f += c;
    }
    Num::Float(f)
}

/// A float as a JSON value (null for one JSON can't hold).
pub fn float_value(f: f64) -> Value {
    Number::from_f64(f).map_or(Value::Null, Value::Number)
}

/// Python's truthiness of a JSON value.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
    }
}

/// `str(v)`, as an f-string writes a JSON value.
pub fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        _ => py_repr(v),
    }
}

/// `repr(v)`.
pub fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => (if *b { "True" } else { "False" }).into(),
        Value::Number(_) => Num::of(v).expect("a number").py_str(),
        Value::String(s) => repr_str(s),
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter().map(|(k, x)| format!("{}: {}", repr_str(k), py_repr(x))).collect::<Vec<_>>().join(", ")
        ),
    }
}

/// `repr(s)` for a string: single quotes unless it holds one and no double quote.
pub fn repr_str(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::from(q);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || (0x7f..0xa1).contains(&(c as u32)) => {
                let _ = write!(out, "\\x{:02x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

/// `_str_or_none`: a non-empty string, else None.
pub fn str_or_none(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

/// `s[:n]`, counted in characters.
pub fn prefix(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// An optional string as a JSON value.
pub fn opt(s: &Option<String>) -> Value {
    s.as_ref().map_or(Value::Null, |x| Value::String(x.clone()))
}

/// A JSON object from `(key, value)` pairs, in order.
pub fn obj<const N: usize>(items: [(&str, Value); N]) -> Value {
    Value::Object(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect::<Map<_, _>>())
}

/// `f"{n:,}"` for an int.
pub fn group_int(i: i128) -> String {
    let digits = i.unsigned_abs().to_string();
    let mut out = String::new();
    for (k, c) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if i < 0 { format!("-{out}") } else { out }
}

/// `f"{Decimal(str(x)).quantize(Decimal('0.01'), ROUND_HALF_UP):,}"`.
pub fn decimal_2(x: Num) -> String {
    if !x.f().is_finite() {
        return x.py_str();
    }
    let s = x.py_str();
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest.to_string()),
        None => (false, s),
    };
    // digits × 10^exp
    let (mant, exp) = match s.split_once('e') {
        Some((m, e)) => (m.to_string(), e.parse::<i64>().unwrap_or(0)),
        None => (s.clone(), 0),
    };
    let (ip, fp) = mant.split_once('.').unwrap_or((&mant, ""));
    let mut digits: Vec<u8> = format!("{ip}{fp}").bytes().map(|b| b - b'0').collect();
    let exp = exp - fp.len() as i64;
    if exp > -2 {
        digits.extend(std::iter::repeat_n(0, (exp + 2) as usize));
    } else if exp < -2 {
        let drop = (-2 - exp) as usize;
        let up = if drop <= digits.len() { digits[digits.len() - drop] >= 5 } else { false };
        digits.truncate(digits.len().saturating_sub(drop));
        if up {
            let mut i = digits.len();
            loop {
                if i == 0 {
                    digits.insert(0, 1);
                    break;
                }
                i -= 1;
                if digits[i] == 9 {
                    digits[i] = 0;
                } else {
                    digits[i] += 1;
                    break;
                }
            }
        }
    }
    while digits.len() < 3 {
        digits.insert(0, 0);
    }
    let (int_part, frac) = digits.split_at(digits.len() - 2);
    let int_str: String = int_part.iter().map(|d| (b'0' + d) as char).collect();
    let int_str = int_str.trim_start_matches('0');
    let int_str = if int_str.is_empty() { "0" } else { int_str };
    let grouped = group_int(int_str.parse::<i128>().unwrap_or(0));
    let frac: String = frac.iter().map(|d| (b'0' + d) as char).collect();
    format!("{}{grouped}.{frac}", if neg { "-" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn repr_matches_python() {
        for (x, s) in [
            (0.1, "0.1"),
            (1e-5, "1e-05"),
            (1.5e-5, "1.5e-05"),
            (0.0001, "0.0001"),
            (1e16, "1e+16"),
            (1e15, "1000000000000000.0"),
            (123.456, "123.456"),
            (100.0, "100.0"),
            (-0.0, "-0.0"),
            (5e-324, "5e-324"),
            (1.7976931348623157e308, "1.7976931348623157e+308"),
        ] {
            assert_eq!(float_repr(x), s);
        }
    }

    #[test]
    fn round_matches_python() {
        assert_eq!(round_f(0.125, 2), 0.12);
        assert_eq!(round_f(0.375, 2), 0.38);
        assert_eq!(round_f(2.675, 2), 2.67);
        assert_eq!(round_f(1.0 / 3.0 * 100.0, 2), 33.33);
    }

    #[test]
    fn dumps_matches_python() {
        let v = json!({"b": [1, 2.5, null, true], "a": {"é": "x\n\u{1}\"\\"}, "c": [], "d": {}});
        assert_eq!(
            String::from_utf8(dumps(&v)).unwrap(),
            r#"{"a":{"é":"x\n\u0001\"\\"},"b":[1,2.5,null,true],"c":[],"d":{}}"#
        );
        assert_eq!(
            dumps_pretty(&json!({"b": [1], "a": "é😀"}), true),
            "{\n  \"a\": \"\\u00e9\\ud83d\\ude00\",\n  \"b\": [\n    1\n  ]\n}"
        );
        assert_eq!(dumps_pretty(&json!({"b": 1, "a": 2}), false), "{\n  \"b\": 1,\n  \"a\": 2\n}");
    }

    #[test]
    fn decimal_2_matches_python() {
        assert_eq!(decimal_2(Num::Float(1.234567)), "1.23");
        assert_eq!(decimal_2(Num::Float(1234.565)), "1,234.57"); // str() is "1234.565": half up
        assert_eq!(decimal_2(Num::Int(12)), "12.00");
        assert_eq!(decimal_2(Num::Float(1e-5)), "0.00");
        assert_eq!(decimal_2(Num::Float(1.5e16)), "15,000,000,000,000,000.00");
        assert_eq!(decimal_2(Num::Float(-0.0)), "-0.00");
        assert_eq!(decimal_2(Num::Float(9.999)), "10.00");
    }

    #[test]
    fn sum_matches_python() {
        let mut xs = vec![Num::Float(0.1); 10];
        xs.extend([Num::Float(1e16), Num::Float(1.0), Num::Float(-1e16)]);
        assert_eq!(sum(xs), Num::Float(2.0));
        assert_eq!(sum([Num::Int(3), Num::Float(0.1), Num::Int(2), Num::Float(0.2)]), Num::Float(5.3));
        assert_eq!(sum([Num::Int(3), Num::Int(4)]), Num::Int(7));
    }

    #[test]
    fn str_of_values() {
        assert_eq!(py_str(&json!(null)), "None");
        assert_eq!(py_str(&json!(5)), "5");
        assert_eq!(py_str(&json!(2.0)), "2.0");
        assert_eq!(py_str(&json!(["a", 1, {"k": false}])), "['a', 1, {'k': False}]");
        assert_eq!(repr_str("it's"), "\"it's\"");
    }
}
