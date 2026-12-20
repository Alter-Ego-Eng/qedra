//! The word table of step 37: senses, verb forms, hypernyms and antonyms
//! from Open English WordNet, classes and frames from VerbNet, reduced by
//! `scripts/build-lexicon.py` and installed by `scripts/fetch-lexicon.sh`
//! (never committed). qed reads it for **hints only**: whether a model is
//! accepted, and what it means, never depend on it. It is off unless
//! `QED_LEXICON` names its directory: speed comes before hints.
//!
//! What hints use most is compiled in (`data/verbs.tsv`, about 70 KB, built
//! by `scripts/build-verbs.py`): the verbs that take an object and the
//! irregular verb forms. It is searched in place, never parsed, so it costs
//! nothing when qed starts.
//!
//! The table is text, one record per line, tab-separated (see the build
//! script): `w` senses, `f` irregular verb forms, `h` hypernyms, `x`
//! antonyms, `c` members of a VerbNet class, `r` frames of a class.
//!
//! qed's own lexicon (`model/lexicon/verbs.tuml`, step 37i) is compiled in
//! and always read first: classes of verbs as models use them (`qed:Control`)
//! and the irregular past participles the passive reads. It needs no fetched
//! data, so hints from it work everywhere; a class of qed's own needs no
//! WordNet sense to relate its members.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The first line of a table this version reads.
pub const HEADER: &str = "# qed lexicon 1";

/// The verbs compiled in: `g FORM LEMMA,...` (irregular forms) and
/// `t LEMMA` (verbs that take an object), sorted, after a header of `#`
/// lines (which sort before both).
static VERBS: &str = include_str!("../data/verbs.tsv");

#[derive(Debug, Default, Clone)]
pub struct Lexicon {
    // The table's text, its lines sorted (as `scripts/build-lexicon.py`
    // writes them), read once per process and kept. Senses (`w`),
    // hypernyms (`h`) and antonyms (`x`), over 200,000 lines, are found by
    // a binary search on it, never parsed: building maps of them took over
    // 100 ms on every command.
    text: &'static str,
    forms: BTreeMap<String, Vec<String>>,
    lemma_of_form: BTreeMap<String, Vec<String>>,
    classes: BTreeMap<String, Vec<String>>,
    frames: BTreeMap<String, Vec<String>>,
    /// Members of qed's own classes, which count as verbs without WordNet.
    own_verbs: BTreeSet<String>,
    /// Whether the compiled-in verbs are read.
    verbs: bool,
}

/// qed's own lexicon, as written in `model/lexicon/verbs.tuml`: verb
/// classes (name, members, frames) and irregular verbs (base, participle).
struct Own {
    classes: Vec<(String, Vec<String>, Vec<String>)>,
    irregular: BTreeMap<String, String>,
}

static OWN: std::sync::LazyLock<Own> = std::sync::LazyLock::new(|| {
    use crate::instances::Datum;
    // Parsing this model reads no passive, so it never needs `OWN` itself.
    let model = crate::tuml::parse(include_str!("../../../model/lexicon/verbs.tuml"))
        .expect("qed's verb lexicon parses");
    let mut own = Own {
        classes: Vec::new(),
        irregular: BTreeMap::new(),
    };
    for i in &model.instances {
        let slot = |f: &str| {
            i.slots
                .iter()
                .find(|s| s.feature == format!("{}.{f}", i.class))
                .map(|s| &s.value)
        };
        let texts = |f: &str| -> Vec<String> {
            match slot(f) {
                Some(Datum::ListDatum { items }) => items
                    .iter()
                    .filter_map(|d| match d {
                        Datum::TextDatum { value } => Some(value.clone()),
                        _ => None,
                    })
                    .collect(),
                Some(Datum::TextDatum { value }) => vec![value.clone()],
                _ => Vec::new(),
            }
        };
        match i.class.as_str() {
            "VerbClass" => {
                own.classes
                    .push((format!("qed:{}", i.name), texts("members"), texts("frames")))
            }
            "IrregularVerb" => {
                if let (Some(b), Some(p)) = (texts("base").pop(), texts("participle").pop()) {
                    own.irregular.insert(b, p);
                }
            }
            _ => {}
        }
    }
    own
});

/// The past participle of an irregular verb (`held` for `hold`), from qed's
/// own lexicon: what the passive reads (step 37h).
pub fn irregular_participle(base: &str) -> Option<&'static str> {
    OWN.irregular.get(base).map(String::as_str)
}

/// Whether a word is the past participle of an irregular verb of qed's
/// lexicon.
pub fn is_irregular_participle(word: &str) -> bool {
    OWN.irregular.values().any(|p| p == word)
}

/// How two verbs are related in WordNet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sense {
    /// They share a sense (`hold` and `contain`).
    Same,
    /// The written verb is a way of doing the declared one (a troponym).
    Narrower,
    /// The declared verb is a way of doing the written one.
    Broader,
}

/// Why a written verb may mean a declared one (step 37f): both are members
/// of one VerbNet class, so they take the same frames, and WordNet relates
/// their senses; they are not antonyms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kinship {
    /// The two verbs, as in the dictionary (`hold`, `contain`).
    pub written: String,
    pub declared: String,
    pub class: String,
    pub sense: Sense,
}

impl Kinship {
    /// Where the kinship comes from: `both in qed's verb class Store`, or
    /// `both in VerbNet class contain-15.4; WordNet gives them a common
    /// sense`.
    pub fn why(&self) -> String {
        if let Some(own) = self.class.strip_prefix("qed:") {
            return format!("both in qed's verb class {own}");
        }
        let how = match self.sense {
            Sense::Same => "WordNet gives them a common sense",
            Sense::Narrower => "WordNet makes it a way of the other",
            Sense::Broader => "WordNet makes the other a way of it",
        };
        format!("both in VerbNet class {}; {how}", self.class)
    }
}

/// The start of the first line of a sorted text not less than `prefix`,
/// or the text's length.
fn lower_bound(text: &str, prefix: &str) -> usize {
    let bytes = text.as_bytes();
    let (mut lo, mut hi) = (0, text.len());
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let start = bytes[..mid]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1)
            .max(lo);
        let end = bytes[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(text.len(), |i| start + i);
        if &text[start..end] < prefix {
            lo = end + 1;
        } else {
            hi = start;
        }
    }
    lo.min(text.len())
}

/// A comma-separated list of the table, or none.
fn split(field: Option<&'static str>) -> Vec<&'static str> {
    field.map_or_else(Vec::new, |f| f.split(',').collect())
}

fn list(field: &str) -> Vec<String> {
    field.split(',').map(str::to_string).collect()
}

impl Lexicon {
    /// Reads a table; refuses one of another version.
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.lines().next() != Some(HEADER) {
            return Err(format!("not a word table of this version (\"{HEADER}\")"));
        }
        // A table written by the build script is sorted; a small one
        // written by hand (tests) is sorted here.
        let text = if text.len() < 1 << 16 {
            let mut lines: Vec<&str> = text.lines().collect();
            lines.sort_unstable();
            lines.join("\n") + "\n"
        } else {
            text.to_owned()
        };
        // Kept for the process: lookups borrow from it.
        let text: &'static str = Box::leak(text.into_boxed_str());
        let mut lx = Lexicon {
            text,
            ..Lexicon::default()
        };
        let unreadable = |line: &str| format!("unreadable line in the word table: {line}");
        for line in lx.section("f") {
            let (lemma, forms) = line.split_once('\t').ok_or_else(|| unreadable(line))?;
            for form in list(forms) {
                lx.lemma_of_form
                    .entry(form)
                    .or_default()
                    .push(lemma.to_string());
            }
            lx.forms.insert(lemma.to_string(), list(forms));
        }
        for line in lx.section("c") {
            let (class, members) = line.split_once('\t').ok_or_else(|| unreadable(line))?;
            for m in list(members) {
                lx.classes.entry(m).or_default().push(class.to_string());
            }
        }
        for line in lx.section("r") {
            let (class, frame) = line.split_once('\t').ok_or_else(|| unreadable(line))?;
            lx.frames
                .entry(class.to_string())
                .or_default()
                .push(frame.to_string());
        }
        Ok(lx)
    }

    /// The lines of one kind of record, without the kind.
    fn section(&self, kind: &str) -> Vec<&'static str> {
        let text = self.text;
        let prefix = format!("{kind}\t");
        text[lower_bound(text, &prefix)..]
            .lines()
            .take_while(|l| l.starts_with(&prefix))
            .map(|l| &l[prefix.len()..])
            .collect()
    }

    /// The last field of the record whose other fields are `key` (joined by
    /// tabs, the kind first), found by a binary search.
    fn lookup(&self, key: &str) -> Option<&'static str> {
        let text = self.text;
        let prefix = format!("{key}\t");
        let line = text[lower_bound(text, &prefix)..].lines().next()?;
        line.strip_prefix(prefix.as_str())
    }

    /// Where the table is, when it is turned on: `$QED_LEXICON/lexicon.tsv`
    /// (`scripts/fetch-lexicon.sh` builds it in
    /// `~/.local/share/qed/lexicon`). Without `QED_LEXICON`, none: the
    /// table is never read by default, even when it is installed.
    pub fn path() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("QED_LEXICON")?).join("lexicon.tsv"))
    }

    /// qed's own lexicon and the compiled-in verbs, with the table if it
    /// is turned on and readable.
    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| Self::parse(&t).ok())
            .unwrap_or_default()
            .with_own()
            .with_verbs()
    }

    /// This lexicon with the compiled-in verbs.
    pub fn with_verbs(mut self) -> Self {
        self.verbs = true;
        self
    }

    /// The last field of a compiled-in record, if they are read.
    fn verb_record(&self, key: &str) -> Option<&'static str> {
        if !self.verbs {
            return None;
        }
        let prefix = format!("{key}\t");
        VERBS[lower_bound(VERBS, &prefix)..]
            .lines()
            .next()?
            .strip_prefix(prefix.as_str())
    }

    /// Whether the compiled-in verbs say `lemma` takes an object.
    fn takes_object(&self, lemma: &str) -> bool {
        self.verbs
            && VERBS[lower_bound(VERBS, &format!("t\t{lemma}"))..]
                .lines()
                .next()
                == Some(&format!("t\t{lemma}"))
    }

    /// Whether a verb takes an object: a VerbNet class of it (or a class of
    /// qed's own) has a frame `NP:... V NP:...`.
    pub fn transitive(&self, lemma: &str) -> bool {
        self.takes_object(lemma)
            || self.classes(lemma).iter().any(|c| {
                self.frames(c)
                    .iter()
                    .any(|f| f.starts_with("NP:") && f.contains(" V NP:"))
            })
    }

    /// This lexicon with qed's own added, its classes first.
    pub fn with_own(mut self) -> Self {
        for (class, members, frames) in &OWN.classes {
            for m in members {
                self.classes
                    .entry(m.clone())
                    .or_default()
                    .insert(0, class.clone());
                self.own_verbs.insert(m.clone());
            }
            self.frames.insert(class.clone(), frames.clone());
        }
        for (base, participle) in &OWN.irregular {
            let lemmas = self.lemma_of_form.entry(participle.clone()).or_default();
            if !lemmas.contains(base) {
                lemmas.push(base.clone());
            }
            self.own_verbs.insert(base.clone());
        }
        self
    }

    fn is_verb(&self, lemma: &str) -> bool {
        self.own_verbs.contains(lemma)
            || self.takes_object(lemma)
            || self.lookup(&format!("w\t{lemma}\tv")).is_some()
    }

    /// The verbs a written word may be a form of: itself, the base of a
    /// third person (`holds`, `carries`), of an irregular form (`held`) or
    /// of a regular past (`contained`, `stopped`, `carried`).
    pub fn verb_lemmas(&self, word: &str) -> Vec<String> {
        let mut out = BTreeSet::new();
        let mut try_ = |b: String| {
            if self.is_verb(&b) {
                out.insert(b);
            }
        };
        try_(word.to_string());
        for l in self.lemma_of_form.get(word).into_iter().flatten() {
            try_(l.clone());
        }
        for l in split(self.verb_record(&format!("g\t{word}"))) {
            try_(l.to_string());
        }
        for (end, by) in [
            ("ies", "y"),
            ("es", ""),
            ("s", ""),
            ("ied", "y"),
            ("ed", ""),
            ("d", ""),
        ] {
            if let Some(stem) = word.strip_suffix(end) {
                try_(format!("{stem}{by}"));
                // `stopped`: the doubled consonant.
                let c: Vec<char> = stem.chars().collect();
                if end == "ed" && c.len() > 2 && c[c.len() - 1] == c[c.len() - 2] {
                    try_(c[..c.len() - 1].iter().collect());
                }
            }
        }
        out.into_iter().collect()
    }

    /// The irregular forms of a verb (`held` for `hold`).
    pub fn forms(&self, lemma: &str) -> &[String] {
        self.forms.get(lemma).map_or(&[], Vec::as_slice)
    }

    /// The VerbNet classes a verb is a member of.
    pub fn classes(&self, lemma: &str) -> &[String] {
        self.classes.get(lemma).map_or(&[], Vec::as_slice)
    }

    /// The frames of a VerbNet class (`NP:Agent V NP:Theme`).
    pub fn frames(&self, class: &str) -> &[String] {
        self.frames.get(class).map_or(&[], Vec::as_slice)
    }

    fn verb_senses(&self, lemma: &str) -> Vec<&'static str> {
        split(self.lookup(&format!("w\t{lemma}\tv")))
    }

    /// Whether a sense of `lemma` has one of `targets` among its hypernyms,
    /// at most `depth` steps up.
    fn below(&self, lemma: &str, targets: &[&str], depth: usize) -> bool {
        let mut level: BTreeSet<&str> = self.verb_senses(lemma).into_iter().collect();
        for _ in 0..depth {
            let next: BTreeSet<&str> = level
                .iter()
                .flat_map(|s| split(self.lookup(&format!("h\t{s}"))))
                .collect();
            if next.iter().any(|s| targets.iter().any(|t| t == s)) {
                return true;
            }
            level = next;
        }
        false
    }

    /// Whether the verb written (as written: `holds`, `held`) may mean the
    /// verb declared (`contains`): the evidence of step 37f, or nothing.
    pub fn kinship(&self, written: &str, declared: &str) -> Option<Kinship> {
        for a in self.verb_lemmas(written) {
            for b in self.verb_lemmas(declared) {
                if a == b || split(self.lookup(&format!("x\t{a}\tv"))).contains(&b.as_str()) {
                    continue;
                }
                let Some(class) = self
                    .classes(&a)
                    .iter()
                    .find(|c| self.classes(&b).contains(c))
                else {
                    continue;
                };
                let (sa, sb) = (self.verb_senses(&a), self.verb_senses(&b));
                // A class of qed's own groups verbs of one meaning in models.
                let sense = if class.starts_with("qed:") || sa.iter().any(|s| sb.contains(s)) {
                    Sense::Same
                } else if self.below(&a, &sb, 2) {
                    Sense::Narrower
                } else if self.below(&b, &sa, 2) {
                    Sense::Broader
                } else {
                    continue;
                };
                return Some(Kinship {
                    written: a.clone(),
                    declared: b.clone(),
                    class: class.clone(),
                    sense,
                });
            }
        }
        None
    }

    /// Whether two different words or phrases (`client`, `customer`)
    /// share a sense as nouns or as adjectives (step 37b).
    pub fn same_sense(&self, a: &str, b: &str) -> bool {
        a != b
            && ["n", "a"].iter().any(|pos| {
                let get = |w: &str| split(self.lookup(&format!("w\t{w}\t{pos}")));
                let (x, y) = (get(a), get(b));
                x.iter().any(|s| y.contains(s))
            })
    }

    /// The hint for a clause whose verb matches no reading: for each pair
    /// (verb as written, verb of a reading whose ends the clause names), the
    /// first with a kinship.
    pub fn verb_hint(&self, pairs: &[(String, String)]) -> Option<String> {
        pairs.iter().find_map(|(w, d)| {
            let k = self.kinship(w, d)?;
            Some(format!(
                "\"{}\" may mean \"{}\" ({}): use the verb \"{}\", or declare a reading with \"{}\"",
                k.written,
                k.declared,
                k.why(),
                k.declared,
                k.written
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hand-written entries, in the table's form (not the data).
    pub(crate) const TABLE: &str = "# qed lexicon 1
# test entries
c\tcontain-1\tcontain,hold
c\tmove-2\tlift,raise,lower
f\thold\theld
h\t3-v\t1-v
w\tcontain\tv\t1-v,2-v
w\thold\tv\t1-v,4-v
w\tlift\tv\t5-v
w\traise\tv\t5-v,6-v
w\tlower\tv\t7-v
w\tcarry\tv\t3-v
x\traise\tv\tlower
x\tlower\tv\traise
r\tcontain-1\tNP:Pivot V NP:Theme
";

    /// A table too large to be sorted on reading is searched as written,
    /// sorted by the build script: every record is found, absent ones not.
    #[test]
    fn a_large_sorted_table_is_searched_without_an_index() {
        let mut lines: Vec<String> = (0..4000)
            .flat_map(|i| {
                [
                    format!("h\t{i:05}-v\t{:05}-v", i + 1),
                    format!("w\tverb{i:05}\tv\t{i:05}-v"),
                ]
            })
            .collect();
        lines.sort();
        let text = format!("{HEADER}\n{}\n", lines.join("\n"));
        assert!(text.len() >= 1 << 16);
        let lx = Lexicon::parse(&text).unwrap();
        for i in [0, 1, 1999, 3999] {
            assert!(lx.is_verb(&format!("verb{i:05}")), "{i}");
            assert_eq!(
                lx.lookup(&format!("h\t{i:05}-v")),
                Some(format!("{:05}-v", i + 1).as_str())
            );
        }
        assert!(!lx.is_verb("verb04000"));
        assert!(!lx.is_verb("verb"));
        assert_eq!(lx.lookup("h\t99999-v"), None);
    }

    /// The compiled-in verbs need no table: irregular forms and verbs that
    /// take an object, found by binary search past the notices.
    #[test]
    fn compiled_in_verbs_need_no_table() {
        let lx = Lexicon::default().with_verbs();
        assert_eq!(lx.verb_lemmas("bought"), ["buy"]);
        assert_eq!(lx.verb_lemmas("shelters"), ["shelter"]);
        assert!(lx.transitive("shelter") && lx.transitive("buy"));
        assert!(!lx.transitive("qwerty"));
        // Without them, nothing but qed's own lexicon.
        assert!(Lexicon::default().verb_lemmas("bought").is_empty());
        assert!(VERBS.starts_with("# qed verbs 1\n"));
        assert!(VERBS.contains("VerbNet 3.0 License"));
    }

    #[test]
    fn reads_forms_and_kinship() {
        let lx = Lexicon::parse(TABLE).unwrap();
        assert_eq!(lx.verb_lemmas("held"), ["hold"]);
        assert_eq!(lx.verb_lemmas("holds"), ["hold"]);
        assert_eq!(lx.verb_lemmas("contained"), ["contain"]);
        assert_eq!(lx.verb_lemmas("carries"), ["carry"]);
        assert_eq!(
            lx.kinship("holds", "contains"),
            Some(Kinship {
                written: "hold".into(),
                declared: "contain".into(),
                class: "contain-1".into(),
                sense: Sense::Same
            })
        );
        assert_eq!(
            lx.kinship("lifts", "raises").map(|k| k.sense),
            Some(Sense::Same)
        );
        // Antonyms in one class are never proposed; nor verbs in no common class.
        assert_eq!(lx.kinship("lowers", "raises"), None);
        assert_eq!(lx.kinship("carries", "contains"), None);
        assert_eq!(lx.frames("contain-1"), ["NP:Pivot V NP:Theme"]);
        let hint = lx
            .verb_hint(&[("holds".into(), "contains".into())])
            .unwrap();
        assert!(hint.contains("contain-1"), "{hint}");
        assert!(Lexicon::parse("# qed lexicon 0\n").is_err());
    }
}
