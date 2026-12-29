//! Reads the beginning of a .gguf file: what kind of model it is and how much memory a context takes.
//! The weights are never read. A file may come from anywhere, so every length in it is checked.

use std::collections::HashMap;
use std::io::{BufReader, Error, ErrorKind, Read, Result};
use std::path::Path;

/// More than any real header has; a broken file ends here.
const MAX_TEXT: u64 = 16 * 1024 * 1024;
const MAX_ITEMS: u64 = 4096;

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Number(f64),
    Text(String),
    List(Vec<f64>),
    Other,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Header {
    pub arch: String,
    /// "model", "mmproj", "adapter", …; empty in older files.
    pub kind: String,
    pub context: u64,
    /// The memory each token of the context takes, and the part that does not grow with it.
    pub per_token: u64,
    pub fixed: u64,
    /// How it pools, for models that compare texts: 4 means it ranks.
    pub pooling: Option<u64>,
}

fn broken(what: &str) -> Error {
    Error::new(ErrorKind::InvalidData, what.to_string())
}

struct Reader<R>(R);

impl<R: Read> Reader<R> {
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut out = [0; N];
        self.0.read_exact(&mut out)?;
        Ok(out)
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.bytes()?))
    }
    fn text(&mut self) -> Result<String> {
        let length = self.u64()?;
        if length > MAX_TEXT {
            return Err(broken("a text is too long"));
        }
        let mut out = Vec::new();
        (&mut self.0).take(length).read_to_end(&mut out)?;
        if out.len() as u64 != length {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }
    fn value(&mut self, kind: u32) -> Result<Value> {
        Ok(Value::Number(match kind {
            0 => self.bytes::<1>()?[0].into(),
            1 => i8::from_le_bytes(self.bytes()?).into(),
            2 => u16::from_le_bytes(self.bytes()?).into(),
            3 => i16::from_le_bytes(self.bytes()?).into(),
            4 => self.u32()?.into(),
            5 => i32::from_le_bytes(self.bytes()?).into(),
            6 => f32::from_le_bytes(self.bytes()?).into(),
            7 => self.bytes::<1>()?[0].into(),
            8 => return Ok(Value::Text(self.text()?)),
            9 => {
                let (kind, length) = (self.u32()?, self.u64()?);
                if kind == 9 || length > MAX_ITEMS {
                    return Err(broken("a list is too long"));
                }
                let mut out = Vec::new();
                for _ in 0..length {
                    match self.value(kind)? {
                        Value::Number(n) => out.push(n),
                        _ => continue,
                    }
                }
                return Ok(if out.is_empty() { Value::Other } else { Value::List(out) });
            }
            10 => self.u64()? as f64,
            11 => i64::from_le_bytes(self.bytes()?) as f64,
            12 => f64::from_le_bytes(self.bytes()?),
            _ => return Err(broken("unknown kind of value")),
        }))
    }
}

pub fn read(path: &Path) -> Result<Header> {
    parse(BufReader::new(std::fs::File::open(path)?))
}

fn parse(from: impl Read) -> Result<Header> {
    let mut from = Reader(from);
    if &from.bytes::<4>()? != b"GGUF" || from.u32()? < 2 {
        return Err(broken("not a GGUF file"));
    }
    let (_tensors, count) = (from.u64()?, from.u64()?);
    let mut found = HashMap::new();
    for _ in 0..count.min(MAX_ITEMS) {
        let key = from.text()?;
        // The word list follows: long, and nothing after it matters here.
        if key.starts_with("tokenizer.") {
            break;
        }
        let kind = from.u32()?;
        found.insert(key, from.value(kind)?);
    }
    let text = |key: &str| match found.get(key) {
        Some(Value::Text(text)) => text.clone(),
        _ => String::new(),
    };
    let arch = text("general.architecture");
    if arch.is_empty() {
        return Err(broken("it does not say what model it is"));
    }
    let own = |key: &str| found.get(&format!("{arch}.{key}"));
    let number = |key: &str| match own(key) {
        Some(Value::Number(n)) if *n >= 0.0 => Some(*n as u64),
        _ => None,
    };
    let layer = |key: &str, i: usize| match own(key) {
        Some(Value::Number(n)) => Some(*n as u64),
        Some(Value::List(list)) => list.get(i).map(|n| *n as u64),
        _ => None,
    };
    let heads = |i: usize| layer("attention.head_count", i).unwrap_or(0);
    let each = |i: usize| number("embedding_length").unwrap_or(0) / heads(i).max(1);
    let layers = number("block_count").unwrap_or(0).min(MAX_ITEMS) as usize;
    let window = number("attention.sliding_window").unwrap_or(0);
    // Every n-th layer remembers the whole context, the others only a summary of it.
    let every = number("full_attention_interval").unwrap_or(1).max(1) as usize;
    let (mut per_token, mut fixed) = (0u64, 0u64);
    for i in (0..layers).filter(|i| (i + 1) % every == 0) {
        let kept = layer("attention.head_count_kv", i).unwrap_or_else(|| heads(i));
        let slides = window > 0 && matches!(own("attention.sliding_window_pattern"), Some(Value::List(l)) if l.get(i) == Some(&1.0));
        let size = |suffix: &str| {
            let of = |name: &str| number(&format!("attention.{name}{suffix}")).or_else(|| number(&format!("attention.{name}"))).unwrap_or_else(|| each(i));
            of("key_length").saturating_add(of("value_length"))
        };
        // Two bytes for each number it keeps.
        let memory = kept.saturating_mul(size(if slides { "_swa" } else { "" })).saturating_mul(2);
        if slides {
            fixed = fixed.saturating_add(memory.saturating_mul(window + 512));
        } else {
            per_token = per_token.saturating_add(memory);
        }
    }
    Ok(Header { kind: text("general.type"), context: number("context_length").unwrap_or(0), per_token, fixed, pooling: number("pooling_type"), arch })
}

/// A small made-up file, for tests here and elsewhere.
#[cfg(test)]
pub fn sample(arch: &str, numbers: &[(&str, u32)]) -> Vec<u8> {
    let text = |t: &str| [&(t.len() as u64).to_le_bytes()[..], t.as_bytes()].concat();
    let mut out = [&b"GGUF"[..], &3u32.to_le_bytes(), &0u64.to_le_bytes(), &(numbers.len() as u64 + 2).to_le_bytes()].concat();
    out.extend([text("general.architecture"), 8u32.to_le_bytes().to_vec(), text(arch)].concat());
    for (key, number) in numbers {
        out.extend([text(&format!("{arch}.{key}")), 4u32.to_le_bytes().to_vec(), number.to_le_bytes().to_vec()].concat());
    }
    // Its list is cut off: nobody may read that far.
    out.extend([text("tokenizer.ggml.tokens"), 9u32.to_le_bytes().to_vec()].concat());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_of_a_context_comes_from_the_header() {
        // Qwen3 1.7B, and Qwen3.5 4B where only every fourth layer keeps the whole context.
        let small = sample("qwen3", &[("block_count", 28), ("context_length", 40960), ("embedding_length", 2048), ("attention.head_count", 16),
            ("attention.head_count_kv", 8), ("attention.key_length", 128), ("attention.value_length", 128)]);
        let header = parse(&small[..]).unwrap();
        assert_eq!((header.arch.as_str(), header.context, header.per_token, header.fixed), ("qwen3", 40960, 114_688, 0));
        let mixed = sample("qwen35", &[("block_count", 32), ("attention.head_count", 16), ("attention.head_count_kv", 4), ("attention.key_length", 256),
            ("attention.value_length", 256), ("full_attention_interval", 4)]);
        assert_eq!(parse(&mixed[..]).unwrap().per_token, 32768);
        // Without lengths of its own, the width is shared by the heads.
        let plain = sample("llama", &[("block_count", 2), ("embedding_length", 64), ("attention.head_count", 4), ("pooling_type", 4)]);
        let header = parse(&plain[..]).unwrap();
        assert_eq!((header.per_token, header.pooling), (2 * 4 * 32 * 2, Some(4)));
    }

    #[test]
    fn a_broken_file_is_an_error_and_never_a_crash() {
        let good = sample("llama", &[("block_count", 2)]);
        for end in 0..good.len() - 40 {
            assert!(parse(&good[..end]).is_err(), "{end}");
        }
        assert!(parse(&b"MZ this is a program"[..]).is_err());
        let endless = [&b"GGUF"[..], &3u32.to_le_bytes(), &0u64.to_le_bytes(), &1u64.to_le_bytes(), &u64::MAX.to_le_bytes()].concat();
        assert!(parse(&endless[..]).is_err());
    }
}
