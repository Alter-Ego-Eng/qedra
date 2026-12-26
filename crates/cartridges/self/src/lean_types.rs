//! The Lean side of the data structures: which unions are nested
//! inductives or have a list type of their own, and the canonical JSON
//! codecs of structures and tagged unions. The fields come from the
//! structure transformation (`model/transformations/structure.tuml`).

use super::*;

impl Meta<'_> {
    /// Whether a union's lists of itself are written as a list type of
    /// its own: it has one, and nothing else makes it nested (an optional
    /// value of itself, or another nested type).
    pub(crate) fn listed(&self, c: &Class) -> bool {
        c.r#abstract
            && self
                .members(c)
                .iter()
                .any(|(_, _, fields)| fields.iter().any(|f| is_self_list(f, &c.name)))
            && !self.nested().contains(c.name.as_str())
    }

    /// The classes that are nested inductives in Lean, or contain one by
    /// value: an abstract class with a variant holding a list or an optional
    /// value of the class itself.
    pub(crate) fn nested(&self) -> BTreeSet<&str> {
        let classes = &self.model.classes;
        let holds = |c: &Class, target: &str, wrapped_only: bool| {
            self.members(c).iter().any(|(_, _, fields)| {
                fields.iter().any(|f| {
                    holds_named(f, target)
                        && (!wrapped_only || f.shape != Shape::Single)
                        && !(wrapped_only && is_self_list(f, target))
                })
            })
        };
        let mut out: BTreeSet<&str> = classes
            .iter()
            .filter(|c| c.r#abstract && holds(c, &c.name, true))
            .map(|c| c.name.as_str())
            .collect();
        loop {
            let more: Vec<&str> = classes
                .iter()
                .filter(|c| !out.contains(c.name.as_str()))
                .filter(|c| out.iter().any(|n| holds(c, n, false)))
                .map(|c| c.name.as_str())
                .collect();
            if more.is_empty() {
                return out;
            }
            out.extend(more);
        }
    }

    /// Canonical JSON of a structure: an object with every field, `null`
    /// for an absent value.
    pub(crate) fn lean_structure_codec(&self, c: &Class) -> String {
        let members = self.members(c);
        let fields = members.first().map_or(&[][..], |(_, _, f)| f);
        let enc: Vec<String> = fields
            .iter()
            .map(|a| {
                format!(
                    "(\"{}\", {} x.{})",
                    a.name,
                    lean_enc(a, None),
                    lean_ident(&a.name)
                )
            })
            .collect();
        let dec: Vec<String> = fields
            .iter()
            .map(|a| {
                format!(
                    "      {} := (← j.getWith {} \"{}\")",
                    lean_ident(&a.name),
                    lean_dec(a, None),
                    a.name
                )
            })
            .collect();
        format!(
            "\ninstance : ToJson {n} where\n  toJson x := .obj #[\n    {}]\n\n\
             instance : FromJson {n} where\n  fromJson? j := do\n    return {{\n{} }}\n",
            enc.join(",\n    "),
            dec.join(",\n"),
            n = c.name
        )
    }

    /// Canonical JSON of a tagged union, externally tagged: `"Tag"` for a
    /// variant without fields, else `{"Tag": {fields}}`. Writing is total,
    /// by the structure of the value (a list of the union's own values
    /// beside it), so that the gate can reason about what it writes; only a
    /// union nested in another type (`nested`) writes with a `partial`
    /// function. Reading is partial: it follows the text.
    pub(crate) fn lean_variant_codec(&self, c: &Class) -> String {
        let n = &c.name;
        let listed = self.listed(c);
        let nested = self.nested().contains(n.as_str());
        let mut s = match (nested, listed) {
            (true, _) => format!("\npartial def {n}.toJsonImpl : {n} → Json\n"),
            (false, true) => format!("\nmutual\ndef {n}.toJsonImpl : {n} → Json\n"),
            (false, false) => format!("\ndef {n}.toJsonImpl : {n} → Json\n"),
        };
        for (name, _, fields) in self.members(c) {
            let binders: String = fields
                .iter()
                .map(|a| format!(" {}", lean_ident(&a.name)))
                .collect();
            if fields.is_empty() {
                s.push_str(&format!("  | .{} => .str \"{}\"\n", lean_ident(name), name));
            } else {
                let enc: Vec<String> = fields
                    .iter()
                    .map(|a| {
                        let f = if listed && is_self_list(a, n) {
                            return format!(
                                "(\"{}\", .arr ({n}List.toJsonItems {}).toArray)",
                                a.name,
                                lean_ident(&a.name)
                            );
                        } else {
                            lean_enc(a, Some(n))
                        };
                        format!("(\"{}\", {f} {})", a.name, lean_ident(&a.name))
                    })
                    .collect();
                s.push_str(&format!(
                    "  | .{}{binders} => .obj #[(\"{}\", .obj #[{}])]\n",
                    lean_ident(name),
                    name,
                    enc.join(", ")
                ));
            }
        }
        if listed {
            s.push_str(&format!(
                "termination_by structural x => x\ndef {n}List.toJsonItems : {n}List → List Json\n  \
                 | .nil => []\n  | .cons h t => {n}.toJsonImpl h :: {n}List.toJsonItems t\n\
                 termination_by structural x => x\nend\n"
            ));
        }
        s.push_str(&format!("\ninstance : ToJson {n} := ⟨{n}.toJsonImpl⟩\n"));
        s.push_str(&format!(
            "\npartial def {n}.fromJsonImpl (j : Json) : Except String {n} := do\n  \
             let (tag, body) ← j.variant\n  match tag with\n"
        ));
        for (name, _, fields) in self.members(c) {
            let args: String = fields
                .iter()
                .map(|a| {
                    let f = if listed && is_self_list(a, n) {
                        format!("(fun j => {n}List.ofArray <$> Json.toArray {n}.fromJsonImpl j)")
                    } else {
                        lean_dec(a, Some(n))
                    };
                    format!(" (← body.getWith {f} \"{}\")", a.name)
                })
                .collect();
            s.push_str(&format!(
                "  | \"{}\" => return .{}{args}\n",
                name,
                lean_ident(name)
            ));
        }
        s.push_str(&format!("  | t => throw s!\"unknown {n} variant {{t}}\"\n"));
        s.push_str(&format!(
            "\ninstance : FromJson {n} := ⟨{n}.fromJsonImpl⟩\n"
        ));
        s
    }
}
