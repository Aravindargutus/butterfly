// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

//! Literal argument lists in build-info.txt. The producer and reader must
//! agree on argument boundaries. No shell, expansion or comment syntax.

use anyhow::{anyhow, ensure, Result};

/// A signature is valid at byte zero only. A second one must not hide
/// the first option on a later line or in a concatenated command record.
pub(crate) fn record(raw: &str) -> Result<&str> {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    ensure!(!text.contains('\u{feff}'), "unexpected UTF-8 byte-order mark inside build-info.txt");
    Ok(text)
}

/// Encode one argument list for a single key=value line. Leave simple flags
/// unchanged so existing records keep their spelling.
pub fn encode<'a>(args: impl IntoIterator<Item = &'a str>) -> Result<String> {
    let mut text = String::new();
    for arg in args {
        ensure!(!arg.contains('\u{feff}'), "cannot record a compiler argument containing a UTF-8 byte-order mark");
        ensure!(!arg.contains(['\0', '\n', '\r']), "cannot record a compiler argument containing NUL or a line break in build-info.txt");
        if !text.is_empty() {
            text.push(' ');
        }
        if arg.is_empty() || arg.contains([' ', '\t', '\'', '"', '\\']) {
            text.push('\'');
            text.push_str(&arg.replace('\'', "'\\''"));
            text.push('\'');
        } else {
            text.push_str(arg);
        }
    }
    Ok(text)
}

/// Decode one word at a time. Quoted and bare pieces can form one argument,
/// including a quoted option name followed by an unquoted '=value'.
pub(crate) fn words(value: &str) -> impl Iterator<Item = Result<String>> + '_ {
    let mut chars = value.chars().peekable();
    std::iter::from_fn(move || {
        while chars.next_if(|c| matches!(c, ' ' | '\t')).is_some() {}
        chars.peek()?;
        let mut word = String::new();
        let mut quote = None;
        while let Some(c) = chars.next() {
            match (quote, c) {
                (_, '\0' | '\r' | '\n') => return Some(Err(anyhow!("NUL or line break in compiler arguments"))),
                (None, ' ' | '\t') => break,
                (None, '\'' | '"') => quote = Some(c),
                (Some(q), _) if q == c => quote = None,
                (Some('\''), _) => word.push(c),
                (q, '\\') => {
                    let Some(next) = chars.next() else { return Some(Err(anyhow!("unfinished escape in compiler arguments"))) };
                    if matches!(next, '\0' | '\r' | '\n') {
                        return Some(Err(anyhow!("NUL or line break in compiler arguments")));
                    }
                    if q == Some('"') && !matches!(next, '"' | '\\' | '$' | '`') {
                        word.push('\\');
                    }
                    word.push(next);
                }
                _ => word.push(c),
            }
        }
        Some(if quote.is_none() { Ok(word) } else { Err(anyhow!("unclosed quote in compiler arguments")) })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_flags_round_trip_without_word_splitting() {
        let args = ["", "x", "a b", "can't", "#", "quote\"here", "path\\", "雪\tfile", "-I/tmp/a --remap-path-prefix more", "-Xclang=-fcoverage-prefix-map=/a b=/c"];
        assert_eq!(words(&encode(args).unwrap()).collect::<Result<Vec<_>>>().unwrap(), args);
        assert_eq!(encode(["-g", "-O0"]).unwrap(), "-g -O0");
        for arg in ["a\nb", "a\rb", "a\0b"] {
            assert!(encode([arg]).is_err());
            assert!(words(arg).next().unwrap().is_err());
            assert!(words(&format!("\\{}", &arg[1..])).next().unwrap().is_err());
        }
    }
}
