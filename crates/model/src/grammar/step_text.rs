//! Texts of STEP files in clear text (ISO 10303-21): between single quotes, in
//! ASCII, with `''` for a quote, `\\` for a backslash, and every other character by an
//! escape (`\X2\00E9\X0\`). Read, an escape is the character it stands for;
//! one that is not well formed, or that stands for a page of characters
//! other than Latin 1, is kept as it is written.

/// The text as a word of a STEP file, its quotes included.
pub fn written(text: &str) -> String {
    let mut out = String::from("'");
    let mut open = false;
    let mut units = [0u16; 2];
    for c in text.chars() {
        let plain = matches!(c, ' '..='~');
        if plain && open {
            out.push_str("\\X0\\");
            open = false;
        }
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            _ if plain => out.push(c),
            _ => {
                if !open {
                    out.push_str("\\X2\\");
                    open = true;
                }
                for u in c.encode_utf16(&mut units) {
                    out.push_str(&format!("{u:04X}"));
                }
            }
        }
    }
    if open {
        out.push_str("\\X0\\");
    }
    out.push('\'');
    out
}

/// How long the text that begins with a quote is, both quotes included; none
/// when it is not closed. In `\S\'` the quote is a character of the text.
pub fn length(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' if bytes.get(i + 1) == Some(&b'\'') => i += 2,
            b'\'' => return Some(i + 1),
            b'\\' if bytes[i..].starts_with(b"\\\\") => i += 2,
            b'\\' if bytes[i..].starts_with(b"\\S\\") && closes_later(&bytes[i + 3..]) => i += 4,
            _ => i += 1,
        }
    }
    None
}

/// Whether what follows `\S\` may be its character: a quote is one unless it ends
/// the text (a path such as `'C:\S\'`, which programs write all the same).
fn closes_later(rest: &[u8]) -> bool {
    match rest.first() {
        Some(b'\'') => !matches!(rest.get(1), None | Some(b',' | b')' | b'\r' | b'\n')),
        Some(b) => b.is_ascii(),
        None => false,
    }
}

/// What the text within the quotes says.
pub fn said(inner: &str) -> String {
    let mut out = String::with_capacity(inner.len());
    let mut rest = inner;
    while let Some(at) = rest.find(['\'', '\\']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // Another page: from here on `\S\` stands for characters unknown here.
        if matches!(rest.as_bytes(), [b'\\', b'P', b'B'..=b'I', b'\\', ..]) {
            break;
        }
        let (c, n) = escape(rest).unwrap_or_else(|| {
            // Kept as written: the mark alone, what follows is read on.
            (rest[..1].to_string(), 1)
        });
        out.push_str(&c);
        rest = &rest[n..];
    }
    out + rest
}

/// The characters an escape at the start of `text` stands for, and its length.
fn escape(text: &str) -> Option<(String, usize)> {
    if text.starts_with("''") {
        return Some(("'".into(), 2));
    }
    if text.starts_with("\\\\") {
        return Some(("\\".into(), 2));
    }
    if let Some(rest) = text.strip_prefix("\\S\\") {
        let c = rest.bytes().next().filter(u8::is_ascii)?;
        return Some((char::from(c + 128).to_string(), 4));
    }
    if let Some(rest) = text.strip_prefix("\\X\\") {
        let b = u8::from_str_radix(hexadecimal(rest.get(..2)?)?, 16).ok()?;
        return Some((char::from(b).to_string(), 5));
    }
    if text.starts_with("\\PA\\") {
        return Some((String::new(), 4));
    }
    let (rest, wide) = match text.strip_prefix("\\X2\\") {
        Some(rest) => (rest, false),
        None => (text.strip_prefix("\\X4\\")?, true),
    };
    let end = rest.find("\\X0\\")?;
    let digits = hexadecimal(&rest[..end])?;
    let size = if wide { 8 } else { 4 };
    if digits.len() % size != 0 {
        return None;
    }
    let numbers = (0..digits.len() / size)
        .map(|i| u32::from_str_radix(&digits[i * size..(i + 1) * size], 16));
    let numbers: Vec<u32> = numbers.collect::<Result<_, _>>().ok()?;
    let read: Option<String> = if wide {
        numbers.into_iter().map(char::from_u32).collect()
    } else {
        String::from_utf16(&numbers.into_iter().map(|n| n as u16).collect::<Vec<_>>()).ok()
    };
    Some((read?, 4 + end + 4))
}

fn hexadecimal(text: &str) -> Option<&str> {
    text.bytes().all(|b| b.is_ascii_hexdigit()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_written_and_read_back() {
        for (text, word) in [
            ("", "''"),
            ("Ada's room", "'Ada''s room'"),
            ("C:\\plans", "'C:\\\\plans'"),
            ("Caffè, 2º", "'Caff\\X2\\00E8\\X0\\, 2\\X2\\00BA\\X0\\'"),
            ("居室", "'\\X2\\5C455BA4\\X0\\'"),
            ("a𝄞b", "'a\\X2\\D834DD1E\\X0\\b'"),
            ("two\nlines", "'two\\X2\\000A\\X0\\lines'"),
        ] {
            assert_eq!(written(text), word);
            assert_eq!(length(&format!("{word},'x'")), Some(word.len()));
            assert_eq!(said(&word[1..word.len() - 1]), text);
        }
    }

    #[test]
    fn what_others_write_is_read_too() {
        for (inner, text) in [
            ("K\\S\\|che", "Küche"),
            ("K\\X\\FCche", "Küche"),
            ("\\PA\\K\\S\\|che", "Küche"),
            ("\\X4\\0001D11E\\X0\\", "𝄞"),
            ("\\S\\' 5", "§ 5"),
            // Not well formed, or of a page this does not know: as written.
            ("C:\\plans\\x", "C:\\plans\\x"),
            ("\\PB\\\\S\\|", "\\PB\\\\S\\|"),
            ("\\X2\\00E", "\\X2\\00E"),
            ("\\X2\\ZZZZ\\X0\\", "\\X2\\ZZZZ\\X0\\"),
            ("\\X\\é", "\\X\\é"),
        ] {
            assert_eq!(said(inner), text, "{inner}");
        }
        assert_eq!(length("'\\S\\' 5'"), Some(8));
        assert_eq!(length("'C:\\S\\',$"), Some(7));
        assert_eq!(length("'a''"), None);
        assert_eq!(length("'\\"), None);
    }
}
