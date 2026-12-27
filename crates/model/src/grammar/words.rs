//! The classes of words a grammar defines (step 50): `? class TAG written
//! as "#" then one or more digits ?`. The pattern is a text format's, a
//! regular one, so an automaton finds where a word ends in one pass and
//! says whether two classes share a word.

use std::collections::HashMap;

use crate::ir::{CharacterKind, Pattern};

/// The pattern in the words of a text format.
pub fn pattern(text: &str) -> Result<Pattern, String> {
    // The model language's own parser reads it, as it reads any format.
    let model = format!("Model Words, version 1.\n\nA Word is text written as {text}.\n");
    let model =
        crate::tuml::parse(&model).map_err(|e| format!("the pattern {text}: {}", e.message))?;
    let [format] = model.formats.as_slice() else {
        return Err(format!("the pattern {text} is more than a pattern"));
    };
    format
        .pattern
        .clone()
        .ok_or_else(|| format!("{text} is no pattern"))
}

/// The most states of an automaton: a count such as `1 to 500` takes one
/// for each character.
const STATES: usize = 4000;

/// No way on.
const DEAD: u16 = u16::MAX;

/// One state: where each character leads.
#[derive(Debug, Clone)]
struct State {
    ascii: [u16; 128],
    /// The characters beyond ASCII that a pattern names.
    named: Vec<(char, u16)>,
    /// Any other character beyond ASCII.
    other: u16,
    accepts: bool,
}

impl State {
    fn next(&self, c: char) -> u16 {
        match usize::try_from(u32::from(c)) {
            Ok(n) if n < 128 => self.ascii[n],
            _ => self
                .named
                .iter()
                .find(|(x, _)| *x == c)
                .map_or(self.other, |x| x.1),
        }
    }
}

/// The words of a pattern, as an automaton.
#[derive(Debug, Clone)]
pub struct Words {
    states: Vec<State>,
}

/// What one step of the pattern reads.
#[derive(Debug, Clone)]
enum One {
    This(char),
    Of(Vec<CharacterKind>, String),
}

impl One {
    fn holds(&self, c: char) -> bool {
        match self {
            One::This(x) => *x == c,
            One::Of(kinds, others) => {
                others.contains(c)
                    || kinds.iter().any(|k| match k {
                        CharacterKind::Digit => c.is_ascii_digit(),
                        CharacterKind::Letter => c.is_ascii_alphabetic(),
                        CharacterKind::Uppercase => c.is_ascii_uppercase(),
                        CharacterKind::Lowercase => c.is_ascii_lowercase(),
                        CharacterKind::Any => c != '\n',
                    })
            }
        }
    }
}

/// The pattern as steps from state to state, some of them free.
#[derive(Default)]
struct Steps {
    free: Vec<Vec<usize>>,
    read: Vec<Option<(One, usize)>>,
}

impl Steps {
    fn state(&mut self) -> Result<usize, String> {
        if self.free.len() > STATES * 4 {
            return Err("the pattern counts too many characters".into());
        }
        self.free.push(Vec::new());
        self.read.push(None);
        Ok(self.free.len() - 1)
    }

    fn one(&mut self, from: usize, one: One) -> Result<usize, String> {
        let (at, to) = (self.state()?, self.state()?);
        self.free[from].push(at);
        self.read[at] = Some((one, to));
        Ok(to)
    }

    /// Adds `p` after the state `from`; gives the state it ends in.
    fn add(&mut self, from: usize, p: &Pattern) -> Result<usize, String> {
        match p {
            Pattern::PatternText { text } => text
                .chars()
                .try_fold(from, |at, c| self.one(at, One::This(c))),
            Pattern::PatternCharacters { kinds, others } => self.one(
                from,
                One::Of(kinds.clone(), others.clone().unwrap_or_default()),
            ),
            Pattern::PatternSequence { parts } => {
                parts.iter().try_fold(from, |at, p| self.add(at, p))
            }
            Pattern::PatternChoice { choices } => {
                let end = self.state()?;
                for c in choices {
                    let start = self.state()?;
                    self.free[from].push(start);
                    let to = self.add(start, c)?;
                    self.free[to].push(end);
                }
                Ok(end)
            }
            Pattern::PatternRepeat {
                pattern,
                minimum,
                maximum,
            } => {
                let mut at = from;
                for _ in 0..*minimum {
                    at = self.add(at, pattern)?;
                }
                let end = self.state()?;
                match maximum {
                    Some(most) => {
                        for _ in *minimum..*most {
                            self.free[at].push(end);
                            at = self.add(at, pattern)?;
                        }
                    }
                    None => {
                        let again = self.state()?;
                        self.free[at].push(again);
                        let to = self.add(again, pattern)?;
                        self.free[to].push(again);
                        at = again;
                    }
                }
                self.free[at].push(end);
                Ok(end)
            }
        }
    }

    /// The states reached for nothing from these.
    fn closed(&self, mut todo: Vec<usize>) -> Vec<usize> {
        let mut seen = std::collections::BTreeSet::new();
        while let Some(s) = todo.pop() {
            if seen.insert(s) {
                todo.extend(&self.free[s]);
            }
        }
        // Those that read, and the last: the others decide nothing.
        seen.into_iter()
            .filter(|s| self.read[*s].is_some() || self.free[*s].is_empty())
            .collect()
    }
}

impl Words {
    pub fn new(p: &Pattern) -> Result<Words, String> {
        let mut steps = Steps::default();
        let start = steps.state()?;
        let last = steps.add(start, p)?;
        let mut named: Vec<char> = steps
            .read
            .iter()
            .flatten()
            .flat_map(|(one, _)| match one {
                One::This(c) => vec![*c],
                One::Of(_, others) => others.chars().collect(),
            })
            .filter(|c| !c.is_ascii())
            .collect();
        named.sort_unstable();
        named.dedup();
        // A character beyond ASCII that no pattern names stands for the rest.
        let other = ('\u{e000}'..)
            .find(|c| !named.contains(c))
            .unwrap_or('\u{e000}');
        let mut sets = vec![steps.closed(vec![start])];
        let mut known: HashMap<Vec<usize>, u16> = HashMap::from([(sets[0].clone(), 0)]);
        let mut states = Vec::new();
        let mut at = 0;
        while at < sets.len() {
            crate::clock::look();
            let set = sets[at].clone();
            let mut to = |c: char| -> Result<u16, String> {
                let next: Vec<usize> = set
                    .iter()
                    .filter_map(|s| steps.read[*s].as_ref())
                    .filter(|(one, _)| one.holds(c))
                    .map(|(_, to)| *to)
                    .collect();
                if next.is_empty() {
                    return Ok(DEAD);
                }
                let next = steps.closed(next);
                if let Some(n) = known.get(&next) {
                    return Ok(*n);
                }
                if sets.len() >= STATES {
                    return Err("the pattern counts too many characters".into());
                }
                let n = sets.len() as u16;
                known.insert(next.clone(), n);
                sets.push(next);
                Ok(n)
            };
            let mut ascii = [DEAD; 128];
            for (n, slot) in ascii.iter_mut().enumerate() {
                *slot = to(char::from(n as u8))?;
            }
            let named = named
                .iter()
                .map(|c| Ok((*c, to(*c)?)))
                .collect::<Result<_, String>>()?;
            states.push(State {
                ascii,
                named,
                other: to(other)?,
                accepts: set.contains(&last),
            });
            at += 1;
        }
        Ok(Words { states })
    }

    /// The length in bytes of the longest word `text` begins with; an empty
    /// word is none.
    pub fn longest(&self, text: &str) -> Option<usize> {
        let (mut at, mut found) = (0usize, None);
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            // One byte is one character in ASCII, where nearly all are.
            let (next, size) = match bytes[i] {
                b if b < 128 => (self.states[at].ascii[usize::from(b)], 1),
                _ => {
                    let c = text[i..].chars().next()?;
                    (self.states[at].next(c), c.len_utf8())
                }
            };
            if next == DEAD {
                break;
            }
            at = usize::from(next);
            i += size;
            if self.states[at].accepts {
                found = Some(i);
            }
        }
        found
    }

    /// Whether the whole text is a word.
    pub fn holds(&self, text: &str) -> bool {
        let mut at = 0u16;
        for c in text.chars() {
            at = self.states[usize::from(at)].next(c);
            if at == DEAD {
                return false;
            }
        }
        self.states[usize::from(at)].accepts
    }

    /// Whether a word may begin with `c`.
    pub fn begins(&self, c: char) -> bool {
        self.states[0].next(c) != DEAD
    }

    /// Whether nothing at all is a word of the class.
    pub fn may_be_empty(&self) -> bool {
        self.states[0].accepts
    }

    /// A word of both classes, if there is one.
    pub fn shared(&self, other: &Words) -> Option<String> {
        let mut seen = std::collections::HashSet::from([(0u16, 0u16)]);
        let mut todo = std::collections::VecDeque::from([(0u16, 0u16, String::new())]);
        while let Some((a, b, word)) = todo.pop_front() {
            let (sa, sb) = (&self.states[usize::from(a)], &other.states[usize::from(b)]);
            if sa.accepts && sb.accepts && !word.is_empty() {
                return Some(word);
            }
            let named = sa.named.iter().chain(&sb.named).map(|x| x.0);
            for c in (0..128u8)
                .rev()
                .map(char::from)
                .chain(named)
                .chain(['\u{f8ff}'])
            {
                let next = (sa.next(c), sb.next(c));
                if next.0 != DEAD && next.1 != DEAD && seen.insert(next) {
                    todo.push_back((next.0, next.1, format!("{word}{c}")));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Words {
        Words::new(&pattern(text).unwrap()).unwrap()
    }

    #[test]
    fn the_longest_word_is_found() {
        let tag = words("\"#\" then one or more digits");
        assert_eq!(tag.longest("#120 = X"), Some(4));
        assert_eq!(tag.longest("# 1"), None);
        assert!(tag.holds("#7") && !tag.holds("#") && !tag.holds("#7 "));
        let number = words(
            "an optional \"-\" then one or more digits then an optional (\".\" then any number of digits)",
        );
        assert_eq!(number.longest("-12.50,"), Some(6));
        assert_eq!(number.longest("12."), Some(3));
        let any = words("\"é\" then 1 to 3 characters");
        assert_eq!(any.longest("éàbcd"), Some("éàbc".len()));
        assert!(!any.holds("é"));
    }

    #[test]
    fn two_classes_share_a_word_or_none() {
        let (whole, decimal, tag) = (
            words("one or more digits"),
            words("one or more digits then an optional (\".\" then one or more digits)"),
            words("\"#\" then one or more digits"),
        );
        assert!(whole.shared(&decimal).is_some());
        assert_eq!(whole.shared(&tag), None);
    }

    #[test]
    fn a_pattern_too_large_is_refused() {
        let p = pattern("1 to 9000 digits").unwrap();
        assert!(Words::new(&p).is_err());
        assert!(pattern("nonsense").is_err());
        assert!(pattern("a digit.\n\nA B is text written as a digit").is_err());
    }
}
