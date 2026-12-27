//! Words of prose (step 64a): counts, names that people gave, and texts that
//! cannot be more than text where they are shown.

/// A count as prose writes it.
pub(super) fn count_words(text: &str) -> String {
    const WORDS: [&str; 11] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    let word = text.parse::<usize>().ok().and_then(|n| WORDS.get(n));
    word.map_or_else(|| text.to_string(), |w| (*w).to_string())
}

/// The most characters of a name in a sentence.
pub(super) const NAME: usize = 90;

/// A name too long for a sentence, cut, with `…` for the rest.
pub(super) fn shortened(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text.to_string(),
    }
}

/// A name that people gave: as it is when it is one capitalised word of
/// letters and digits, else in quotes.
pub(super) fn named(text: &str) -> String {
    let plain = text.len() <= 40
        && text.starts_with(|c: char| c.is_ascii_uppercase())
        && text.chars().all(|c| c.is_ascii_alphanumeric());
    match plain {
        true => text.to_string(),
        false => format!("\"{}\"", shown(&shortened(text, NAME)).replace('"', "'")),
    }
}

/// A text on one line, whose characters that would move the cursor, or turn
/// the direction of what is read, are written by their numbers.
pub(super) fn shown(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\n' | '\r' | '\t' => {
                if !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}' => out.extend(c.escape_unicode()),
            c if c.is_control() => out.extend(c.escape_unicode()),
            c => out.push(c),
        }
    }
    out
}

/// A text as Markdown shows it, whatever it holds: no mark-up, no link, and
/// nobody called on GitHub (`@name`, `#12`).
pub fn markdown(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#' | '|' | '~' | '&' | '!' | '$'
        ) {
            out.push('\\');
        }
        out.push(c);
        if matches!(c, '@' | '#') {
            out += "<!-- -->";
        }
    }
    out.replace("://", ":<!-- -->//")
        .replace("www.", "www<!-- -->.")
}
