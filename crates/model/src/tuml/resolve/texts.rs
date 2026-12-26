//! Kinds of texts (step 59): `email address` is a text with the length, the
//! format and the mark of its kind, unless the attribute or the parameter
//! says otherwise.

use super::*;
use crate::ir::{NamedKind, Sensitivity, TextFormat};

/// What an attribute or a parameter says of its text.
pub(super) struct Written<'a> {
    pub pos: Pos,
    /// Whether the value is a text at all.
    pub text: bool,
    pub kind: Option<&'a Name>,
    pub length: Option<i64>,
    pub min_length: Option<i64>,
    pub format: Option<&'a Ident>,
    pub mark: Option<Mark>,
}

/// What holds of the text: what it says, else what its kind does.
pub(super) struct Text {
    pub named_kind: Option<NamedKind>,
    pub length: Option<i64>,
    pub minimum_length: Option<i64>,
    pub format: Option<String>,
    pub sensitivity: Option<Sensitivity>,
    /// Whether the length is the model's text maximum.
    pub default_length: bool,
}

fn sensitivity(mark: Option<Mark>) -> Option<Sensitivity> {
    match mark? {
        Mark::Personal => Some(Sensitivity::Personal),
        Mark::Secret => Some(Sensitivity::Secret),
        Mark::NotPersonal => None,
    }
}

/// The kind a declaration makes (`A TaxCode is text of exactly 16
/// characters, personal data.`).
pub(super) fn declared(decl: &Decl) -> TextFormat {
    let Decl::Format {
        name,
        synonyms,
        length,
        min_length,
        pattern,
        mark,
        description,
    } = decl
    else {
        unreachable!("a kind of text is declared")
    };
    TextFormat {
        id: name.text.clone(),
        name: name.text.clone(),
        synonyms: synonyms.iter().map(|s| s.text.clone()).collect(),
        length: *length,
        minimum_length: *min_length,
        pattern: pattern.clone(),
        sensitivity: sensitivity(*mark),
        shipped: false,
        description: description.clone(),
    }
}

impl Resolver {
    /// The kind called `name`: the model's or a used model's, else one
    /// shipped with qed whose name the model does not give to something
    /// else.
    fn kind(&self, name: &Name) -> Result<&TextFormat, Error> {
        let written = name.words.join(" ");
        if let Some(k) = self
            .formats
            .values()
            .find(|k| crate::kinds::is_called(k, &written))
        {
            return Ok(k);
        }
        let shipped = crate::kinds::shipped();
        if let Some(k) = shipped
            .iter()
            .find(|k| crate::kinds::is_called(k, &written))
        {
            if !self.names.contains(&k.name) {
                return Ok(k);
            }
            return Err(Error::at(
                name.pos,
                format!(
                    "\"{written}\" is a kind of text of qed, but {} is something else in this model: give that another name, or write \"text\" with its length and format",
                    k.name
                ),
            ));
        }
        let known = self.formats.values().chain(shipped);
        let kinds = known.map(|k| crate::kinds::words(&k.name));
        let types = syntax::TYPES.iter().map(|t| (*t).to_string());
        Err(
            Error::at(name.pos, format!("unknown type \"{written}\"")).about(
                &written,
                types
                    .filter(|t| t != "measure")
                    .chain(kinds)
                    .chain(self.enums.keys().cloned())
                    .chain(self.class_names()),
            ),
        )
    }

    /// What holds of a text: what it says, then what its kind does, then the
    /// text maximum of the model where neither bounds it (its format may).
    pub(super) fn text_of(&self, w: &Written<'_>) -> Result<Text, Error> {
        let mut text = self.said_of(w)?;
        let known = |id: &String| {
            let own = self.formats.get(id);
            own.or_else(|| crate::kinds::shipped().iter().find(|k| k.id == *id))
        };
        let named = text.named_kind.as_ref();
        let by_kind = named.and_then(|k| known(&k.kind)?.length).is_some();
        let pattern = text
            .format
            .as_ref()
            .and_then(|f| known(f)?.pattern.as_ref());
        let by_format = pattern.is_some_and(|p| crate::kinds::longest(p).is_some());
        if !w.text || by_kind || by_format {
            return Ok(text);
        }
        // The same number, stated, is the model's too: printed once.
        text.length = text.length.or(self.text_maximum);
        text.default_length = text.length.is_some() && text.length == self.text_maximum;
        if text.default_length
            && let Some(k) = &mut text.named_kind
        {
            k.own_length = false;
        }
        Ok(text)
    }

    /// What it says as its kind does is the kind's.
    fn said_of(&self, w: &Written<'_>) -> Result<Text, Error> {
        let format = self.format(w.format)?;
        let Some(name) = w.kind else {
            if w.mark == Some(Mark::NotPersonal) {
                return Err(Error::at(
                    w.pos,
                    "only a kind of text that is personal data is \"not personal data\": leave it out",
                ));
            }
            return Ok(Text {
                named_kind: None,
                length: w.length,
                minimum_length: w.min_length,
                format,
                sensitivity: sensitivity(w.mark),
                default_length: false,
            });
        };
        let kind = self.kind(name)?;
        if w.mark == Some(Mark::NotPersonal) && kind.sensitivity != Some(Sensitivity::Personal) {
            return Err(Error::at(
                w.pos,
                format!(
                    "\"{}\" is not personal data already: leave \"not personal data\" out",
                    crate::kinds::words(&kind.name)
                ),
            ));
        }
        let its_format = kind.pattern.is_some().then(|| kind.id.clone());
        let mark = match w.mark {
            Some(_) => sensitivity(w.mark),
            None => kind.sensitivity.clone(),
        };
        let length = w.length.or(kind.length);
        let minimum_length = w.min_length.or(kind.minimum_length);
        Ok(Text {
            named_kind: Some(NamedKind {
                kind: kind.id.clone(),
                own_length: length != kind.length,
                own_minimum: minimum_length != kind.minimum_length,
                own_format: format.is_some() && format != its_format,
                own_mark: mark != kind.sensitivity,
            }),
            length,
            minimum_length,
            format: format.or(its_format),
            sensitivity: mark,
            default_length: false,
        })
    }
}
