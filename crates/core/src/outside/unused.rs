//! What a cartridge holds that nothing uses: a metamodel no step reads or
//! makes, a step no file prints, a mapping no value asks for, a rule no file
//! reaches. Harmless when it runs, and in most cases a mistake: the
//! conformance test says so.

use std::collections::BTreeSet;

use qed_model::conform::Metamodel;
use qed_model::grammars::Term as GrammarTerm;
use qed_model::transformation::Term;

use super::{Loaded, places, places::Problems};

impl Loaded {
    /// Each unused part, as a warning at its place.
    pub fn unused(&self) -> Vec<serde_json::Value> {
        let mut out = Problems::new(&self.name);
        self.metamodels(&mut out);
        self.unread_steps(&mut out);
        self.mappings(&mut out);
        self.rules(&mut out);
        out.done().unwrap_or_default()
    }

    fn metamodels(&self, out: &mut Problems) {
        let mut used: BTreeSet<&str> = self.data.values().map(|(m, _)| m.name.as_str()).collect();
        for s in &self.steps {
            used.extend(s.sources.iter().map(|m| m.name.as_str()));
            used.insert(&s.target.name);
        }
        for (name, (file, _)) in &self.metamodels {
            let package = self
                .metamodels
                .values()
                .any(|(_, m)| used.contains(m.name.as_str()) && m.uses.contains(name));
            if !used.contains(name.as_str()) && !package {
                out.warn(
                    file,
                    1,
                    1,
                    format!("nothing reads or makes the metamodel {name}"),
                );
            }
        }
    }

    fn unread_steps(&self, out: &mut Problems) {
        let named = |name: &str| {
            self.steps
                .iter()
                .any(|s| s.step.inputs.iter().any(|i| i == name))
        };
        for s in &self.steps {
            let printed = self
                .settings
                .files
                .iter()
                .any(|f| self.settings.step_of(f) == s.step.name);
            if !printed && !named(&s.step.name) {
                out.warn(
                    &s.file,
                    1,
                    1,
                    format!(
                        "no file and no step uses what the step `{}` makes",
                        s.step.name
                    ),
                );
            }
        }
        for name in self.data.keys().filter(|n| !named(n)) {
            out.warn(name, 1, 1, format!("no step reads the data `{name}`"));
        }
    }

    /// The mappings that make no class any value asks for, for all the
    /// steps that run one transformation together.
    fn mappings(&self, out: &mut Problems) {
        let files: BTreeSet<&str> = self.steps.iter().map(|s| s.file.as_str()).collect();
        for file in files {
            let steps: Vec<_> = self.steps.iter().filter(|s| s.file == file).collect();
            let t = &steps[0].transformation;
            let target = Metamodel::new(&steps[0].target);
            let mut asked: Vec<(&str, Option<&str>)> = Vec::new();
            let mut terms: Vec<&Term> = t.derived.iter().map(|d| &d.value).collect();
            for m in &t.mappings {
                terms.extend(m.items.iter().map(|i| &i.value));
            }
            while let Some(term) = terms.pop() {
                if let Term::Make { made, label, .. } = term {
                    asked.push((made, label.as_deref()));
                }
                terms.extend(term.children());
            }
            for (i, m) in t.mappings.iter().enumerate() {
                let entry = steps.iter().any(|s| match &s.entry {
                    None => i == 0,
                    Some(_) => m.label == s.entry,
                });
                let wanted = asked.iter().any(|(made, label)| {
                    m.label.as_deref() == *label && target.is_a(&m.made, made)
                });
                if !entry && !wanted {
                    let source = m.sources.first().map_or("", |s| s.class.as_str());
                    let said = format!("Make {} from {source}: nothing asks for it", m.made);
                    let (line, column) = places::in_transformation(&steps[0].text, &said);
                    out.warn(file, line, column, said);
                }
            }
        }
    }

    fn rules(&self, out: &mut Problems) {
        fn refs<'t>(t: &'t GrammarTerm, out: &mut Vec<&'t str>) {
            if let GrammarTerm::RuleRef { rule } = t {
                out.push(rule);
            }
            t.children().into_iter().for_each(|c| refs(c, out));
        }
        for (path, g) in &self.grammars {
            let mut todo: Vec<&str> = self
                .settings
                .files
                .iter()
                .filter(|f| f.grammar == *path)
                .map(|f| f.rule.as_deref().unwrap_or(&g.grammar.start))
                .collect();
            let mut reached: BTreeSet<&str> = BTreeSet::new();
            while let Some(r) = todo.pop() {
                if reached.insert(r)
                    && let Some(rule) = g.grammar.rules.iter().find(|x| x.name == r)
                {
                    refs(&rule.body, &mut todo);
                }
            }
            for r in g
                .grammar
                .rules
                .iter()
                .filter(|r| !reached.contains(r.name.as_str()))
            {
                out.warn(
                    &g.file,
                    places::of_rule(&g.text, &r.name),
                    1,
                    format!("no file is printed with the rule {}", r.name),
                );
            }
        }
    }
}
