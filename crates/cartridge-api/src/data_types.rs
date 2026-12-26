//! The types of a model's data, whatever the language that writes them
//! (step 60g): what `model/transformations/data-types.tuml` makes, with the
//! inputs it was made from, for the cartridges that write them in a
//! language (`python-types`, `typescript-types`).

use std::sync::LazyLock;

use qed_mda::profile::Types;
use qed_model::ir::{Model, Pattern, Unit};
use qed_model::transformation::Transformation;
use qed_model::{metamodels, tuml};
use serde_json::Value;

use crate::{CartridgeError, Input, pattern};

/// The types of a model, and what they were made from: each a value for the
/// transformation that writes them.
pub struct DataTypes {
    /// The model, with the packages it uses.
    pub model: Model,
    /// The settings of the profile, or the defaults.
    pub settings: Types,
    /// An instance of `model/self/data-types.tuml`.
    pub types: Value,
    /// An instance of `model/self/qed.tuml`.
    pub source: Value,
    /// An instance of `model/self/profile.tuml`.
    pub profile: Value,
}

/// The types of the input's model; none when the profile writes the types of
/// other models only.
pub fn made(input: &Input<'_>) -> Result<Option<DataTypes>, CartridgeError> {
    static DATA: LazyLock<Transformation> = LazyLock::new(|| {
        tuml::transformation::parse(include_str!(
            "../../../model/transformations/data-types.tuml"
        ))
        .unwrap_or_else(|e| panic!("model/transformations/data-types.tuml: {e}"))
    });
    let settings = input.settings.and_then(|p| p.types.clone());
    let settings = settings.unwrap_or_default();
    if !settings.models.is_empty() && !settings.models.contains(&input.model.name) {
        return Ok(None);
    }
    let fail = |e: serde_json::Error| CartridgeError::Transformation(format!("types: {e}"));
    // The packages of a metamodel are one package of types.
    let model = prepared(&tuml::workspace::compose(input.model, input.used));
    let mut profile = input.settings.cloned().unwrap_or_else(|| qed_mda::Profile {
        name: input.profile.into(),
        ..qed_mda::Profile::parse("name = \"types\"\ncartridges = []").expect("a profile")
    });
    profile.types = Some(settings.clone());
    let source = serde_json::to_value(&model).map_err(fail)?;
    let profile = serde_json::to_value(profile.to_model()).map_err(fail)?;
    let types = qed_transform::run(
        &DATA,
        &[metamodels::qed(), metamodels::profile()],
        metamodels::data_types(),
        &[source.clone(), profile.clone()],
    )
    // A refusal says its element first, one a line.
    .map_err(CartridgeError::Transformation)?;
    Ok(Some(DataTypes {
        model,
        settings,
        types,
        source,
        profile,
    }))
}

/// The model with what a transformation cannot compute: the pattern of each
/// format as one text, its regular expression, and each unit named as a
/// type is (`square metres with 2 decimals` is `SquareMetres`).
fn prepared(model: &Model) -> Model {
    let mut model = model.clone();
    for f in &mut model.formats {
        f.pattern = f.pattern.as_ref().map(|p| Pattern::PatternText {
            text: pattern::regex(p),
        });
    }
    let name = |unit: &mut Unit, decimals: Option<i64>| {
        let bare = match decimals {
            Some(d) => unit.name.trim_end_matches(&format!(" with {d} decimals")),
            None => &unit.name,
        };
        let words = bare.split(|c: char| !c.is_ascii_alphanumeric());
        unit.name = words
            .filter_map(|w| Some((w.chars().next()?, w)))
            .map(|(first, w)| format!("{}{}", first.to_ascii_uppercase(), &w[1..]))
            .collect();
    };
    for a in model.classes.iter_mut().flat_map(|c| &mut c.attrs) {
        if let Some(u) = &mut a.unit {
            name(u, a.decimals);
        }
    }
    model
}
