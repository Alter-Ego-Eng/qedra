//! A file open for reading: its records by number and by GlobalId, and which refer
//! to which.

use qed_records::Document;
use serde_json::{Map, Value};

use crate::format::{self, Version};
use crate::identity::{hex, is_global_id, sha256};

/// What somebody may answer to a refusal that asks a question: the field of the change that
/// answers it, and the values it may have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub field: String,
    pub values: Vec<String>,
}

/// Why nothing was done, in words: each reason; and, where the refusal is a question, what may
/// be answered (so that whoever asks does not read the words of the sentence).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub reasons: Vec<String>,
    pub choices: Vec<Choice>,
}

impl Refused {
    /// A refusal with these reasons and no question.
    pub fn of(reasons: Vec<String>) -> Refused {
        Refused {
            reasons,
            choices: Vec::new(),
        }
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reasons.join("\n"))
    }
}

impl std::error::Error for Refused {}

impl From<String> for Refused {
    fn from(why: String) -> Refused {
        Refused::of(vec![why])
    }
}

pub type Done<T> = Result<T, Refused>;

pub fn refuse<T>(why: impl Into<String>) -> Done<T> {
    Err(Refused::of(vec![why.into()]))
}

/// A refusal that is a question: `field` of the change may be answered with one of `values`.
pub fn ask<T>(why: impl Into<String>, field: &str, values: &[&str]) -> Done<T> {
    Err(Refused {
        reasons: vec![why.into()],
        choices: vec![Choice {
            field: field.into(),
            values: values.iter().map(|v| (*v).into()).collect(),
        }],
    })
}

/// A record with its attributes.
#[derive(Debug, Clone)]
pub struct Record {
    /// `#12`.
    pub number: String,
    pub class: String,
    pub fields: Map<String, Value>,
}

impl Record {
    /// A value that is there.
    pub fn text(&self, name: &str) -> Option<&str> {
        self.fields.get(name)?.as_str()
    }

    /// The same, or nothing said.
    pub fn said(&self, name: &str) -> &str {
        self.text(name).unwrap_or_default()
    }

    pub fn list(&self, name: &str) -> Vec<String> {
        let items = self.fields.get(name).and_then(Value::as_array);
        let text = |v: &Value| v.as_str().map(String::from);
        items.into_iter().flatten().filter_map(text).collect()
    }

    /// What a person calls it: `the window 'North' (#12)`.
    pub fn called(&self) -> String {
        let what = match self.said("what") {
            "" => self.class.as_str(),
            what => what,
        };
        let what = match what {
            "Space" => "space",
            "Window" => "window",
            "Door" => "door",
            "Wall" => "wall",
            "Opening" => "opening",
            "Storey" => "storey",
            what if self.text("what").is_some() => what,
            _ => "record",
        };
        let name = [self.said("longName"), self.said("name")]
            .into_iter()
            .find(|n| !n.is_empty());
        match name {
            Some(n) => format!("{what} '{n}' ({})", self.number),
            None => format!("{what} {}", self.number),
        }
    }
}

/// A building's file, read.
#[derive(Debug, Clone)]
pub struct Building {
    pub document: Document,
    pub version: Version,
    /// The version in the file's own words: `IFC4X3_ADD2`.
    pub schema: String,
    /// Whether the file is not UTF-8: then each byte is one character, and is
    /// written back as that byte.
    bytewise: bool,
}

impl Building {
    pub fn read(data: &[u8]) -> Done<Building> {
        let (text, bytewise) = match std::str::from_utf8(data) {
            Ok(text) => (text.to_string(), false),
            Err(_) => (data.iter().map(|b| char::from(*b)).collect(), true),
        };
        Self::of_text(text, bytewise)
    }

    pub fn of_text(text: String, bytewise: bool) -> Done<Building> {
        if !text
            .trim_start_matches('\u{feff}')
            .trim_start()
            .starts_with("ISO-10303-21")
        {
            return refuse(
                "this is no IFC file in clear text: it does not begin with ISO-10303-21",
            );
        }
        let Some(schema) = format::schema(&text) else {
            return refuse("the file does not say its version (FILE_SCHEMA)");
        };
        let Some(version) = Version::named(&schema) else {
            return refuse(format!(
                "the file is written in {schema}: IFC2X3, IFC4 and IFC4X3 are read"
            ));
        };
        let document = version.reader()?.read(text).map_err(|all| {
            let one = |p: &qed_records::Problem| {
                format!("line {}, column {}: {}", p.line, p.column, p.message)
            };
            Refused::of(all.iter().map(one).collect())
        })?;
        Ok(Building {
            document,
            version,
            schema,
            bytewise,
        })
    }

    pub fn is_bytewise(&self) -> bool {
        self.bytewise
    }

    /// The file, byte for byte.
    pub fn bytes(&self) -> Vec<u8> {
        let text = self.document.text();
        match self.bytewise {
            // New texts are ASCII, so every character is one byte.
            true => text
                .chars()
                .map(|c| u8::try_from(c).unwrap_or(b'?'))
                .collect(),
            false => text.as_bytes().to_vec(),
        }
    }

    /// What the file is, for identifiers made from it.
    pub fn digest(&self) -> String {
        hex(&sha256(&self.bytes()))
    }

    pub fn at(&self, place: usize) -> Record {
        let value = self.document.record(place);
        let class = self.document.class(place).to_string();
        let fields = match value {
            Value::Object(mut o) => match o.remove(&class) {
                Some(Value::Object(fields)) => fields,
                _ => o,
            },
            _ => Map::new(),
        };
        Record {
            number: self.document.id(place).unwrap_or_default().to_string(),
            class,
            fields,
        }
    }

    pub fn find(&self, number: &str) -> Option<Record> {
        self.document.find(number).map(|r| self.at(r))
    }

    /// The record a reference leads to; or why there is none.
    pub fn get(&self, number: &str) -> Done<Record> {
        match self.find(number) {
            Some(r) => Ok(r),
            None if self.document.is_doubled(number) => {
                refuse(format!("two records of the file are called {number}"))
            }
            None => refuse(format!(
                "the file refers to {number}, which is no record of it"
            )),
        }
    }

    /// The records of a class, by place.
    pub fn of_class<'a>(&'a self, class: &'a str) -> impl Iterator<Item = usize> + 'a {
        (0..self.document.len()).filter(move |r| self.document.class(*r) == class)
    }

    /// The things of one of `classes` that `name` names: a GlobalId, or a number.
    pub fn named(&self, name: &str, classes: &[&str]) -> Done<Record> {
        let what = classes.join(" or ").to_lowercase();
        let found = if name.starts_with('#') {
            self.get(name)?
        } else {
            if !is_global_id(name) {
                return refuse(format!(
                    "{name:?} names nothing: give the GlobalId of a {what}, or its number (`#12`)"
                ));
            }
            let quoted = format!("'{name}'");
            let (exact, others): (Vec<Record>, Vec<Record>) = (0..self.document.len())
                .filter(|r| self.document.text()[self.document.span(*r)].contains(&quoted))
                .map(|r| self.at(r))
                .filter(|r| r.said("globalId") == name || r.class == "Other")
                .partition(|r| r.class != "Other");
            let all = if exact.is_empty() { others } else { exact };
            match all.as_slice() {
                [one] => one.clone(),
                [] => return refuse(format!("nothing in the file has the GlobalId {name}")),
                _ => {
                    let who: Vec<&str> = all.iter().map(|r| r.number.as_str()).collect();
                    return refuse(format!(
                        "{} have the GlobalId {name}: which one is meant is not guessed",
                        who.join(" and ")
                    ));
                }
            }
        };
        if classes.contains(&found.class.as_str()) {
            return Ok(found);
        }
        let place = self.document.find(&found.number);
        match place.and_then(|p| self.document.misfit(p)) {
            Some(p) => refuse(format!(
                "{} is not written as its kind is, and is left alone: line {}, column {}: {}",
                found.number, p.line, p.column, p.message
            )),
            None => refuse(format!(
                "{} is no {what}, but {}",
                found.number,
                self.kind(&found.number)
            )),
        }
    }

    /// The kind of a record as the file writes it: `IFCWINDOW`.
    pub fn kind(&self, number: &str) -> String {
        let Some(place) = self.document.find(number) else {
            return String::new();
        };
        let text = &self.document.text()[self.document.span(place)];
        let after = text.split_once('=').map_or("", |x| x.1).trim_start();
        after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect()
    }

    /// The records that refer to `number`, once each, in the order of the file.
    pub fn referrers(&self, number: &str) -> Vec<usize> {
        let Some(place) = self.document.find(number) else {
            return Vec::new();
        };
        let mut all: Vec<usize> = (self.document.referrers(place).iter())
            .map(|r| r.record)
            .collect();
        all.dedup();
        all
    }

    /// The records of `class` that refer to `number` by the attribute `through`.
    pub fn relations(&self, number: &str, class: &str, through: &str) -> Vec<Record> {
        (self.referrers(number).into_iter())
            .filter(|r| self.document.class(*r) == class)
            .map(|r| self.at(r))
            .filter(|r| {
                r.text(through) == Some(number) || r.list(through).iter().any(|x| x == number)
            })
            .collect()
    }
}
