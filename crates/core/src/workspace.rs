//! Named texts, among which `uses` finds the other models: held in memory,
//! or read from the disk as they are asked for.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use qed_mda::Profile;
use qed_model::ir::Model;
use qed_model::tuml::workspace::{self, Directory};
use qed_model::{canonical, tuml};

use crate::{Error, Result};

/// The texts a command works on, each named by its path. A model finds the
/// models it uses among the `.tuml` texts of its own directory, as files do.
///
/// ```
/// use qed_core::Workspace;
/// let ws = Workspace::new([
///     ("shop.tuml", "Model Shop, version 1, uses Catalog.\n\nAn Order has:\n  - product: reference to Product\n"),
///     ("catalog.tuml", "Model Catalog, version 1.\n\nA Product has:\n  - code: identifier\n"),
/// ]);
/// assert_eq!(ws.model("shop.tuml").unwrap().uses, ["Catalog"]);
/// ```
#[derive(Debug, Clone)]
pub struct Workspace(Source);

#[derive(Debug, Clone)]
enum Source {
    Memory(Arc<BTreeMap<String, Arc<str>>>),
    Disk,
    /// The disk, with another text for one name.
    Over(String, Arc<str>),
}

/// The name of a file, written with `/` on every platform, as names of a
/// workspace are.
pub fn name_of(path: &std::path::Path) -> String {
    let name = path.display().to_string();
    if cfg!(windows) {
        name.replace('\\', "/")
    } else {
        name
    }
}

/// A name without a leading `./`, which names the same text.
fn plain(name: &str) -> &str {
    name.strip_prefix("./").unwrap_or(name)
}

/// The directory of a name, `""` for the workspace's own.
fn directory_of(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |(d, _)| d)
}

impl Workspace {
    /// These texts, held in memory: no file is ever read.
    pub fn new<N: AsRef<str>, T: Into<Arc<str>>>(
        texts: impl IntoIterator<Item = (N, T)>,
    ) -> Workspace {
        let texts = texts.into_iter();
        Workspace(Source::Memory(Arc::new(
            texts
                .map(|(n, t)| (plain(n.as_ref()).to_string(), t.into()))
                .collect(),
        )))
    }

    /// The files of the disk, read when they are asked for, relative to
    /// where the program runs.
    pub fn on_disk() -> Workspace {
        Workspace(Source::Disk)
    }

    /// The same texts with `text` as the one called `name`: from the disk,
    /// the others are still read as they are asked for.
    #[must_use]
    pub fn with(&self, name: &str, text: &str) -> Workspace {
        Workspace(match &self.0 {
            Source::Memory(texts) => {
                let mut texts = (**texts).clone();
                texts.insert(plain(name).to_string(), text.into());
                Source::Memory(Arc::new(texts))
            }
            Source::Disk => Source::Over(plain(name).to_string(), text.into()),
            Source::Over(..) => Source::Over(plain(name).to_string(), text.into()),
        })
    }

    /// The texts held in memory, by name; none for the disk.
    pub fn texts(&self) -> impl Iterator<Item = (&str, &str)> + Clone {
        let texts = match &self.0 {
            Source::Memory(texts) => Some(texts.iter()),
            Source::Disk | Source::Over(..) => None,
        };
        texts.into_iter().flatten().map(|(n, t)| (n.as_str(), &**t))
    }

    /// The text of that name.
    pub fn text(&self, name: &str) -> Result<String> {
        match &self.0 {
            Source::Memory(texts) => texts
                .get(plain(name))
                .map(ToString::to_string)
                .ok_or_else(|| Error::Misuse(format!("the workspace has no text named {name}"))),
            Source::Over(n, t) if n == plain(name) => Ok(t.to_string()),
            Source::Disk | Source::Over(..) => {
                std::fs::read_to_string(name).map_err(|e| Error::Misuse(e.to_string()))
            }
        }
    }

    /// The text of that name, `None` when there is none.
    pub(crate) fn text_if_any(&self, name: &str) -> Result<Option<String>> {
        match &self.0 {
            Source::Memory(texts) => Ok(texts.get(plain(name)).map(ToString::to_string)),
            Source::Over(n, t) if n == plain(name) => Ok(Some(t.to_string())),
            Source::Disk | Source::Over(..) => match std::fs::read_to_string(name) {
                Ok(t) => Ok(Some(t)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(Error::Misuse(e.to_string())),
            },
        }
    }

    pub(crate) fn exists(&self, name: &str) -> bool {
        match &self.0 {
            Source::Memory(texts) => texts.contains_key(plain(name)),
            Source::Over(n, _) if n == plain(name) => true,
            Source::Disk | Source::Over(..) => Path::new(name).exists(),
        }
    }

    /// The models of a directory, `""` for the workspace's own.
    pub(crate) fn models_in(&self, directory: &str) -> Directory {
        match &self.0 {
            Source::Memory(texts) => Directory::of_texts(
                texts
                    .iter()
                    .filter(|(n, _)| directory_of(n) == plain(directory) && n.ends_with(".tuml"))
                    // Beside a file without a directory, as on the disk.
                    .map(|(n, t)| match n.contains('/') {
                        true => (PathBuf::from(n), t.to_string()),
                        false => (Path::new(".").join(n), t.to_string()),
                    }),
            ),
            Source::Disk | Source::Over(..) => workspace::models_in(Path::new(match directory {
                "" => ".",
                d => d,
            })),
        }
    }

    /// The models beside the file of that name.
    pub(crate) fn models_beside(&self, name: &str) -> Directory {
        match &self.0 {
            Source::Memory(_) => self.models_in(directory_of(plain(name))),
            Source::Disk | Source::Over(..) => workspace::models_in(
                Path::new(name)
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new(".")),
            ),
        }
    }

    /// The models the model in `text`, called `name`, uses, with what they
    /// use: each before those that use it.
    pub fn used(&self, name: &str, text: &str) -> Result<Vec<Model>> {
        workspace::used_models_from(text.to_string(), || self.models_beside(name))
            .map_err(Error::unread)
    }

    /// The text at `path`, written relative to the directory of the text
    /// called `beside`, with the name it has here. It never leaves that
    /// directory: `path` has no `..`, and no link leads out of it.
    pub(crate) fn text_beside(&self, beside: &str, path: &str) -> Result<(String, String)> {
        let directory = directory_of(plain(beside));
        let name = match directory {
            "" if beside.starts_with('/') => format!("/{path}"),
            "" => path.to_string(),
            d => format!("{d}/{path}"),
        };
        if !qed_mda::outside::is_inside(path) {
            return Err(Error::Misuse(format!(
                "{path:?} may leave the directory of {beside}"
            )));
        }
        if !matches!(self.0, Source::Memory(_)) {
            let whole = |p: &Path| {
                std::fs::canonicalize(p).map_err(|e| Error::Misuse(format!("{}: {e}", p.display())))
            };
            let directory = match (directory, beside.starts_with('/')) {
                ("", true) => "/",
                ("", false) => ".",
                (d, _) => d,
            };
            let within = whole(Path::new(directory))?;
            if !whole(Path::new(&name))?.starts_with(&within) {
                return Err(Error::Misuse(format!(
                    "{name} leads out of the directory of {beside}"
                )));
            }
        }
        let text = self
            .text(&name)
            .map_err(|e| Error::Misuse(format!("{name}: {e}")))?;
        Ok((name, text))
    }

    /// The profile in the text at `path`. From the disk, `{profile_dir}` in
    /// its commands stands for the file's directory.
    pub fn profile_at(&self, path: &str) -> Result<Profile> {
        let misuse = |e: String| Error::Misuse(format!("{path}: {e}"));
        let text = match &self.0 {
            Source::Memory(_) => self.text(path)?,
            Source::Disk | Source::Over(..) => {
                self.text(path).map_err(|e| misuse(e.to_string()))?
            }
        };
        let mut p = Profile::parse(&text).map_err(misuse)?;
        p.file = Some(path.to_string());
        if !matches!(self.0, Source::Memory(_)) {
            let dir = match Path::new(path).parent() {
                Some(d) if !d.as_os_str().is_empty() => d,
                _ => Path::new("."),
            };
            p.dir = Some(std::fs::canonicalize(dir).map_err(|e| misuse(e.to_string()))?);
        }
        Ok(p)
    }

    /// The profile called `name`: the text `profiles/NAME.toml`.
    pub fn profile(&self, name: &str) -> Result<Profile> {
        self.profile_at(&format!("profiles/{name}.toml"))
    }

    /// The model of that name: `.tuml`, or canonical IR JSON.
    pub fn model(&self, name: &str) -> Result<Model> {
        let text = self.text(name)?;
        if name.ends_with(".tuml") {
            tuml::parse_with(&text, &self.used(name, &text)?)
                .map_err(|e| Error::unread(format!("{name}: {e}")))
        } else {
            canonical::from_str(&text).map_err(Error::unread)
        }
    }
}
