//! Values the model marks as secret (step 58): `src/secret.rs` of the
//! service, the fields of the requests that take one, and what the handlers
//! do with it. An object read from the store never holds one.

use qed_cartridge_api::{CartridgeError, rust};
use qed_model::ir::{Attribute, Model};
use qed_model::psm::{HashedSecret, Platform, Table};

use crate::domain::{View, unsupported};

pub struct SecretView<'a> {
    pub kept: &'a HashedSecret,
    attr: &'a Attribute,
    /// The field of a request (`access_code`).
    ident: String,
    /// The functions of the secret start with it (`patient_access_code`).
    prefix: String,
}

/// The most characters of a secret whose model gives none.
const MOST: i64 = 1024;

pub fn of<'a>(
    model: &'a Model,
    platform: &'a Platform,
    table: &Table,
) -> Result<Vec<SecretView<'a>>, CartridgeError> {
    let mut out = Vec::new();
    for kept in &platform.database.secrets {
        if kept.owner != table.name {
            continue;
        }
        let attrs = model.classes.iter().flat_map(|c| &c.attrs);
        let attr = attrs
            .into_iter()
            .find(|a| a.id == kept.source)
            .ok_or_else(|| unsupported(&kept.source, "no such attribute"))?;
        if attr.format.is_some() {
            return Err(unsupported(
                &attr.id,
                "a secret written in a format is not checked yet: give it a length only",
            ));
        }
        let name = qed_model::naming::snake(&attr.name);
        out.push(SecretView {
            kept,
            attr,
            ident: rust::ident(&name),
            prefix: format!("{}_{name}", table.name),
        });
    }
    Ok(out)
}

impl SecretView<'_> {
    /// The function that answers a guess.
    pub fn handler(&self) -> String {
        format!("{}_check", self.prefix)
    }

    /// Local names no other local of a handler has.
    fn given(&self) -> String {
        format!("{}_given", self.ident.trim_start_matches("r#"))
    }

    fn hash(&self) -> String {
        format!("{}_hash", self.ident.trim_start_matches("r#"))
    }

    pub fn new_field(&self) -> String {
        if self.kept.required {
            format!("    pub {}: crate::secret::Secret,\n", self.ident)
        } else {
            format!(
                "    #[serde(default)]\n    pub {}: Option<crate::secret::Secret>,\n",
                self.ident
            )
        }
    }

    pub fn changes_field(&self) -> String {
        if self.kept.required {
            format!(
                "    #[serde(default)]\n    pub {}: Option<crate::secret::Secret>,\n",
                self.ident
            )
        } else {
            format!(
                "    #[serde(default, deserialize_with = \"present\")]\n    pub {}: Option<Option<crate::secret::Secret>>,\n",
                self.ident
            )
        }
    }

    /// Taken from the request and checked, before anything is stored.
    pub fn take(&self, from: &str) -> String {
        let (given, ident, p) = (self.given(), &self.ident, &self.prefix);
        let pattern = match (from, self.kept.required) {
            ("new", true) => {
                return format!(
                    "    let {given} = {from}.{ident}.clone();\n    secret::{p}::fits(&{given})?;\n"
                );
            }
            ("new", false) | (_, true) => "Some(given)",
            _ => "Some(Some(given))",
        };
        format!(
            "    let {given} = {from}.{ident}.clone();\n    if let {pattern} = &{given} {{\n        secret::{p}::fits(given)?;\n    }}\n"
        )
    }

    /// Hashed, before a transaction holds anything.
    pub fn hashed(&self, from: &str) -> String {
        let (given, hash) = (self.given(), self.hash());
        match (from, self.kept.required) {
            ("new", true) => format!("    let {hash} = {given}.hash().await?;\n"),
            ("new", false) | (_, true) => format!(
                "    let {hash} = match {given} {{\n        Some(given) => Some(given.hash().await?),\n        None => None,\n    }};\n"
            ),
            _ => format!(
                "    let {hash} = match {given} {{\n        Some(Some(given)) => Some(Some(given.hash().await?)),\n        Some(None) => Some(None),\n        None => None,\n    }};\n"
            ),
        }
    }

    /// Stored with its object, in the same transaction.
    pub fn put(&self, from: &str) -> String {
        let (hash, p) = (self.hash(), &self.prefix);
        let call = |value: &str| format!("secret::{p}::put(&*tx, item.id, {value}).await?;");
        match (from, self.kept.required) {
            ("new", true) => format!("    {}\n", call(&format!("Some(&{hash})"))),
            ("new", false) => format!("    {}\n", call(&format!("{hash}.as_ref()"))),
            (_, true) => format!(
                "    if let Some(hash) = &{hash} {{\n        {}\n    }}\n",
                call("Some(hash)")
            ),
            _ => format!(
                "    if let Some(hash) = &{hash} {{\n        {}\n    }}\n",
                call("hash.as_ref()")
            ),
        }
    }

    /// The body of the handler that answers a guess.
    pub fn answer(&self) -> String {
        let (p, owner) = (&self.prefix, &self.kept.owner);
        format!(
            "    let mut db = app.pool.get().await?;\n    let tx = db.transaction().await?;\n    let answer = secret::{p}::is(&*tx, id, guess.guess).await?;\n    if answer.is_none() {{\n        // It has no such secret, or there is no such object.\n        store::{owner}_get(&*tx, id, false).await?;\n    }}\n    // Whatever the answer: a wrong guess counts.\n    tx.commit().await?;\n    let matches = answer.unwrap_or(false);\n    Ok(Json(secret::Checked {{ matches }}))\n}}\n"
        )
    }

    /// Its statements and functions in `src/secret.rs`.
    fn functions(&self) -> String {
        let words = qed_model::naming::words(&self.attr.name);
        let class = self.attr.id.split('.').next().unwrap_or_default();
        let fewest = self.kept.min_length.unwrap_or(1).max(1);
        let most = self.kept.max_length.unwrap_or(MOST);
        let size = if fewest == most {
            format!("exactly {most}")
        } else {
            format!("from {fewest} to {most}")
        };
        let text = include_str!("../templates/secret-of.rs")
            .replace("{{TITLE}}", &format!("The {words} of a {class}"))
            .replace("{{FN}}", &self.prefix)
            .replace("{{TABLE}}", &self.kept.name)
            .replace("{{KEY}}", &format!("{}_id", self.kept.owner))
            .replace("{{GUESSES}}", &self.kept.guesses.to_string())
            .replace("{{MINUTES}}", &self.kept.wait_minutes.to_string())
            .replace("{{WORDS}}", &format!("the {words} of a {class}"))
            .replace("{{FEWEST}}", &fewest.to_string())
            .replace("{{MOST}}", &most.to_string())
            .replace("{{ELEMENT}}", &rust::string(&self.attr.id))
            .replace(
                "{{MESSAGE}}",
                &rust::string(&format!("the {words} must have {size} characters")),
            );
        text.lines().map(broken).collect()
    }
}

/// A line as rustfmt leaves it: a constant too long for one line has its
/// value on the next, when it fits there.
fn broken(line: &str) -> String {
    if line.len() > 100
        && let Some((name, value)) = line.split_once(" = ")
        && name.starts_with("    const ")
        && value.len() + 8 <= 100
    {
        return format!("{name} =\n        {value}\n");
    }
    format!("{line}\n")
}

/// `src/secret.rs`, when a class has a secret.
pub fn secret_rs(view: &View<'_>, header: &str) -> Option<String> {
    let secrets: Vec<&SecretView<'_>> = view.classes.iter().flat_map(|c| &c.secrets).collect();
    if secrets.is_empty() {
        return None;
    }
    let mut s = format!("{header}{}", include_str!("../templates/secret.rs"));
    for x in secrets {
        s.push_str(&x.functions());
    }
    Some(s)
}

/// `src/error.rs`, with the error of too many guesses when there is a secret
/// to guess.
pub fn errors(guessed: bool) -> String {
    let (variant, answer) = if guessed {
        (GUESSES, TOO_MANY)
    } else {
        ("", "")
    };
    include_str!("../templates/error.rs")
        .replace("{{GUESSES}}", variant)
        .replace("{{TOO_MANY}}", answer)
}

const GUESSES: &str = r#"    /// Too many wrong guesses at a secret of an object.
    Guesses,
"#;

const TOO_MANY: &str = r#"            ApiError::Guesses => (
                StatusCode::TOO_MANY_REQUESTS,
                json!({
                    "error": "guesses",
                    "message": "too many wrong guesses: try again later",
                }),
            ),
"#;
