//! `qed check`: the arguments of the command, and the directory it walks.

use qed_core::{Workspace, checking};

use super::*;

/// A profile `qed check` adds the refusals of: by name (`--profile NAME`,
/// `profiles/NAME.toml`) or by file (`--profile-file PATH`, a profile kept
/// anywhere, as `qed gen --profile-file`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Chosen<'a> {
    Name(&'a str),
    File(&'a str),
}

impl Chosen<'_> {
    /// The profile and the name its diagnostics carry.
    fn load(self) -> Result<(String, qed_mda::Profile)> {
        match self {
            Chosen::Name(name) => Ok((name.to_string(), load_profile(name)?)),
            Chosen::File(path) => {
                let p = load_profile_file(path)?;
                Ok((p.name.clone(), p))
            }
        }
    }
}

pub(super) fn check(file: &str, format: Format, profiles: &[Chosen<'_>]) -> Result<()> {
    // A profile that cannot be read fails before the gate runs.
    let profiles = profiles
        .iter()
        .map(|c| c.load())
        .collect::<Result<Vec<_>>>()?;
    let ws = Workspace::on_disk();
    let result = if std::path::Path::new(file).is_dir() {
        checking::check_together(&ws, file, &models_under(file)?, &profiles, &tools())
    } else {
        checking::check(&ws, file, &profiles, &tools())
    };
    let checked = or_refused("check", file, format, result)?;
    print!("{}", checked.render(format, &tools()));
    if checked.found.no_error() {
        Ok(())
    } else {
        Err(Rejected.into())
    }
}

/// Every `.tuml` file under a directory, in order.
fn models_under(dir: &str) -> Result<Vec<String>> {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) -> std::io::Result<()> {
        for e in std::fs::read_dir(dir)? {
            let p = e?.path();
            if p.is_dir() {
                walk(&p, out)?;
            } else if p.extension().is_some_and(|x| x == "tuml") {
                out.push(p);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(std::path::Path::new(dir), &mut files)?;
    files.sort();
    Ok(files.iter().map(|f| qed_core::name_of(f)).collect())
}

/// What the profile called `name` refuses in a model, as diagnostics.
pub(super) fn profile_diagnostics(
    model: &Model,
    used: &[Model],
    name: &str,
) -> Result<Vec<Diagnostic>> {
    Ok(checking::profile_diagnostics(
        &Workspace::on_disk(),
        model,
        used,
        name,
        &load_profile(name)?,
        &tools(),
    )?)
}
