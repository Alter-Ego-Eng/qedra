//! What turns the schema of one version of a model, with the rows it holds,
//! into the schema of another, and back (steps 40h and 64c).
//!
//! Both schemas are made as they are for an empty database, and compared. A
//! step holds its statements in both directions, made by the same functions
//! with the sides exchanged; going back runs the steps in reverse. What only
//! a person can decide stops the migration ([`Statement::Undecided`], or a
//! constraint that the rows break), and PostgreSQL then undoes all of it.
//!
//! Statements of the first phases, which take away, use the old names; those
//! after the renames the new ones.

use std::collections::{BTreeMap, BTreeSet};

use qed_cartridge_api::CartridgeError;
use qed_model::grammar::unparse::print;
use qed_model::ir::{Attribute, Expr, Model, TypeRef};
use qed_model::plan::{MigrationStep, PlannedMigration, StepKind};
use qed_model::psm::{Column, Platform};
use qed_model::sql::{
    Check, ColumnDefinition, CreateTable, Migration, Reference, Script, Statement,
};

use crate::{GRAMMAR, SqlScope, condition, quote, script_of};

/// A model and its platform.
#[derive(Clone, Copy)]
pub struct Side<'a> {
    pub model: &'a Model,
    pub platform: &'a Platform,
}

/// The model before; the same with the renames followed, its elements in the
/// same order; and the model after.
#[derive(Clone, Copy)]
pub struct Sides<'a> {
    pub was: Side<'a>,
    pub followed: Side<'a>,
    pub will: Side<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Phase {
    DropReferences,
    DropChecks,
    DropColumns,
    DropTables,
    RenameTables,
    RenameColumns,
    RenameOthers,
    Values,
    Types,
    NewTables,
    NewColumns,
    Required,
    NewChecks,
    NewReferences,
    Words,
}

struct Step {
    phase: Phase,
    /// What the plan says of it; none for a name or a comment that only the
    /// database sees.
    says: Option<MigrationStep>,
    forward: Vec<Statement>,
    back: Vec<Statement>,
}

/// A table in the three schemas.
#[derive(Clone, Copy)]
struct Three<'a, T> {
    was: &'a T,
    followed: &'a T,
    will: &'a T,
}

/// The migration, none when the database stays as it is.
pub fn migration(of: Sides<'_>) -> Result<Option<PlannedMigration>, CartridgeError> {
    let schema = |s: Side<'_>| script_of(s.platform, s.model);
    let (was, followed, will) = (schema(of.was)?, schema(of.followed)?, schema(of.will)?);
    let mut m = Maker {
        of,
        names_old: check_names(&was),
        names_new: check_names(&will),
        was: &was,
        followed: &followed,
        will: &will,
        steps: Vec::new(),
    };
    m.tables();
    m.references();
    m.secrets();
    let mut steps = m.steps;
    if steps.is_empty() {
        return Ok(None);
    }
    steps.sort_by_key(|s| s.phase);
    let (old, new) = (of.was.model.version, of.will.model.version);
    let forward: Vec<Statement> = steps.iter().flat_map(|s| s.forward.clone()).collect();
    let back: Vec<Statement> = (steps.iter().rev()).flat_map(|s| s.back.clone()).collect();
    let text = |from: i64, to: i64, statements: Vec<Statement>| {
        let fail = |e: String| CartridgeError::Transformation(format!("migration: {e}"));
        let made = Migration {
            service: of.will.platform.name.clone(),
            old_version: from,
            new_version: to,
            statements,
        };
        let value = serde_json::to_value(&made).map_err(|e| fail(e.to_string()))?;
        print(&GRAMMAR, "migration", &value).map_err(fail)
    };
    Ok(Some(PlannedMigration {
        old_version: old,
        new_version: new,
        forward: text(old, new, forward)?,
        back: text(new, old, back)?,
        steps: steps.into_iter().filter_map(|s| s.says).collect(),
    }))
}

/// The longest name PostgreSQL keeps.
const LONGEST: usize = 63;

/// The name PostgreSQL gives a check without one: the table, the column and
/// `check`, the longer of the first two cut until it fits
/// (`makeObjectName`), with a number when it is taken.
fn check_names(s: &Script) -> BTreeMap<(String, String), Vec<String>> {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut out: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for t in &s.tables {
        for c in &t.columns {
            let mut mine = Vec::new();
            for _ in &c.checks {
                let name = (0..)
                    .map(|n| match n {
                        0 => fitted(&t.name, &c.name, "check"),
                        n => fitted(&t.name, &c.name, &format!("check{n}")),
                    })
                    .find(|n| !taken.contains(n))
                    .expect("numbers do not end");
                taken.insert(name.clone());
                mine.push(name);
            }
            out.insert((t.name.clone(), c.name.clone()), mine);
        }
        taken.insert(t.key.name.clone());
        taken.extend(t.one_owner.clone());
    }
    out
}

fn fitted(table: &str, column: &str, label: &str) -> String {
    let (mut a, mut b) = (table.to_string(), column.to_string());
    while a.len() + b.len() + label.len() + 2 > LONGEST {
        let longer = if a.len() > b.len() { &mut a } else { &mut b };
        longer.pop();
    }
    format!("{a}_{b}_{label}")
}

/// Renames in an order that never gives a name that is still in use: by way
/// of a name of their own when one takes the name of another.
fn in_order(pairs: &[(String, String)]) -> Vec<(String, String)> {
    let meets = pairs
        .iter()
        .any(|(_, to)| pairs.iter().any(|(from, _)| from == to));
    if !meets {
        return pairs.to_vec();
    }
    let between = |n: usize| format!("qed_renamed_{n}");
    let first = pairs
        .iter()
        .enumerate()
        .map(|(n, (from, _))| (from.clone(), between(n)));
    let second = pairs
        .iter()
        .enumerate()
        .map(|(n, (_, to))| (between(n), to.clone()));
    first.chain(second).collect()
}

fn turned(pairs: &[(String, String)]) -> Vec<(String, String)> {
    pairs.iter().map(|(a, b)| (b.clone(), a.clone())).collect()
}

fn step(kind: StepKind, table: &str) -> MigrationStep {
    MigrationStep {
        kind,
        table: table.to_string(),
        column: None,
        old: None,
        new: None,
        restored: true,
        question: None,
    }
}

struct Maker<'a> {
    of: Sides<'a>,
    names_old: BTreeMap<(String, String), Vec<String>>,
    names_new: BTreeMap<(String, String), Vec<String>>,
    was: &'a Script,
    followed: &'a Script,
    will: &'a Script,
    steps: Vec<Step>,
}

impl Maker<'_> {
    fn put(
        &mut self,
        phase: Phase,
        says: Option<MigrationStep>,
        forward: Vec<Statement>,
        back: Vec<Statement>,
    ) {
        self.steps.push(Step {
            phase,
            says,
            forward,
            back,
        });
    }

    fn tables(&mut self) {
        let (was, followed, will) = (self.was, self.followed, self.will);
        let mut renamed = Vec::new();
        for (o, f) in was.tables.iter().zip(&followed.tables) {
            let Some(n) = will.tables.iter().find(|n| n.name == f.name) else {
                let mut says = step(StepKind::TableDropped, &o.name);
                says.restored = false;
                let drop = Statement::DropTable {
                    table: o.name.clone(),
                };
                let mut back = vec![Statement::NewTable {
                    definition: o.clone(),
                }];
                back.extend(words_of(was, &o.name));
                self.put(Phase::DropTables, Some(says), vec![drop], back);
                continue;
            };
            if o.name != n.name {
                renamed.push((o.name.clone(), n.name.clone()));
            }
            self.table(Three {
                was: o,
                followed: f,
                will: n,
            });
        }
        if !renamed.is_empty() {
            let all = |pairs: &[(String, String)]| -> Vec<Statement> {
                (in_order(pairs).into_iter())
                    .map(|(table, new_name)| Statement::RenameTable { table, new_name })
                    .collect()
            };
            for (at, (from, to)) in renamed.iter().enumerate() {
                let mut says = step(StepKind::TableRenamed, from);
                says.new = Some(to.clone());
                // All of them in one place: one may take the name of another.
                let (forward, back) = match at {
                    0 => (all(&renamed), all(&turned(&renamed))),
                    _ => (Vec::new(), Vec::new()),
                };
                self.put(Phase::RenameTables, Some(says), forward, back);
            }
        }
        for n in &will.tables {
            if followed.tables.iter().any(|f| f.name == n.name) {
                continue;
            }
            let mut forward = vec![Statement::NewTable {
                definition: n.clone(),
            }];
            forward.extend(words_of(will, &n.name));
            let drop = Statement::DropTable {
                table: n.name.clone(),
            };
            let says = step(StepKind::TableCreated, &n.name);
            self.put(Phase::NewTables, Some(says), forward, vec![drop]);
        }
    }

    fn table(&mut self, t: Three<'_, CreateTable>) {
        let (old_name, new_name) = (t.was.name.clone(), t.will.name.clone());
        let mut renamed = Vec::new();
        // The constraints of the table that only get another name.
        let mut others = Vec::new();
        for (o, f) in t.was.columns.iter().zip(&t.followed.columns) {
            let Some(n) = t.will.columns.iter().find(|n| n.name == f.name) else {
                let mut says = step(StepKind::ColumnDropped, &old_name);
                says.column = Some(o.name.clone());
                says.restored = false;
                let (back, _) = self.made(self.was, self.of.was, &old_name, o);
                let drop = Statement::DropColumn {
                    table: old_name.clone(),
                    column: o.name.clone(),
                };
                self.put(Phase::DropColumns, Some(says), vec![drop], back);
                continue;
            };
            if o.name != n.name {
                renamed.push((o.name.clone(), n.name.clone()));
            }
            let c = Three {
                was: o,
                followed: f,
                will: n,
            };
            self.column(&old_name, &new_name, c, &mut others);
        }
        if !renamed.is_empty() {
            let all = |pairs: &[(String, String)]| -> Vec<Statement> {
                (in_order(pairs).into_iter())
                    .map(|(column, name)| Statement::RenameColumn {
                        table: new_name.clone(),
                        column,
                        new_name: name,
                    })
                    .collect()
            };
            for (at, (from, to)) in renamed.iter().enumerate() {
                let mut says = step(StepKind::ColumnRenamed, &old_name);
                says.column = Some(from.clone());
                says.new = Some(to.clone());
                let (forward, back) = match at {
                    0 => (all(&renamed), all(&turned(&renamed))),
                    _ => (Vec::new(), Vec::new()),
                };
                self.put(Phase::RenameColumns, Some(says), forward, back);
            }
        }
        for n in &t.will.columns {
            if t.followed.columns.iter().any(|f| f.name == n.name) {
                continue;
            }
            let (forward, filled) = self.made(self.will, self.of.will, &new_name, n);
            let mut says = step(StepKind::ColumnAdded, &new_name);
            says.column = Some(n.name.clone());
            if !filled {
                says.question = Some(format!(
                    "which value of \"{}\" the rows of \"{new_name}\" that are there get",
                    n.name
                ));
            }
            let drop = Statement::DropColumn {
                table: new_name.clone(),
                column: n.name.clone(),
            };
            self.put(Phase::NewColumns, Some(says), forward, vec![drop]);
        }
        self.keys(t, &mut others);
        if !others.is_empty() {
            let all = |pairs: &[(String, String)]| -> Vec<Statement> {
                (in_order(pairs).into_iter())
                    .map(|(constraint, name)| Statement::RenameConstraint {
                        table: new_name.clone(),
                        constraint,
                        new_name: name,
                    })
                    .collect()
            };
            let (forward, back) = (all(&others), all(&turned(&others)));
            self.put(Phase::RenameOthers, None, forward, back);
        }
        let (x, y) = (
            word_of(self.followed, &new_name, None),
            word_of(self.will, &new_name, None),
        );
        if x != y {
            self.describe(&new_name, None, x, y);
        }
    }

    /// The key of a table, and that its rows name one of two owners.
    fn keys(&mut self, t: Three<'_, CreateTable>, others: &mut Vec<(String, String)>) {
        let (old_name, new_name) = (t.was.name.clone(), t.will.name.clone());
        if t.followed.key.columns != t.will.key.columns {
            let question = format!("which key the rows of \"{new_name}\" get");
            self.undecided(
                Phase::Types,
                step(StepKind::KeyChanged, &new_name),
                question,
            );
        } else if t.was.key.name != t.will.key.name {
            others.push((t.was.key.name.clone(), t.will.key.name.clone()));
        }
        let owned = |c: &CreateTable| (c.one_owner.clone(), c.owners.clone());
        if owned(t.followed) == owned(t.will) {
            if let (Some(a), Some(b)) = (&t.was.one_owner, &t.will.one_owner)
                && a != b
            {
                others.push((a.clone(), b.clone()));
            }
            return;
        }
        let (made, gone) = (owner_check, |table: &str, constraint: &str| {
            Statement::DropConstraint {
                table: table.to_string(),
                constraint: constraint.to_string(),
            }
        });
        if let Some(name) = &t.was.one_owner {
            let (forward, back) = (gone(&old_name, name), made(t.was, name));
            self.put(Phase::DropChecks, None, vec![forward], vec![back]);
        }
        if let Some(name) = &t.will.one_owner {
            let mut says = step(StepKind::CheckChanged, &new_name);
            says.question = Some(format!(
                "which one owner each row of \"{new_name}\" has, where it has none or two"
            ));
            let (forward, back) = (made(t.will, name), gone(&new_name, name));
            self.put(Phase::NewChecks, Some(says), vec![forward], vec![back]);
        }
    }

    fn undecided(&mut self, phase: Phase, mut says: MigrationStep, question: String) {
        let stop = |q: &str| {
            vec![Statement::Undecided {
                question: format!("to be decided: {q}"),
            }]
        };
        let (forward, back) = (stop(&question), stop(&question));
        says.question = Some(question);
        says.restored = false;
        self.put(phase, Some(says), forward, back);
    }

    fn describe(
        &mut self,
        table: &str,
        column: Option<&str>,
        a: Option<String>,
        b: Option<String>,
    ) {
        let to = |text: Option<String>| Statement::Describe {
            table: table.to_string(),
            column: column.map(str::to_string),
            text,
        };
        self.put(Phase::Words, None, vec![to(b)], vec![to(a)]);
    }

    /// A column that is not there yet: added empty, filled, then required and
    /// checked. Whether the rows that are there have their value.
    fn made(
        &self,
        script: &Script,
        side: Side<'_>,
        table: &str,
        c: &ColumnDefinition,
    ) -> (Vec<Statement>, bool) {
        let (table, column) = (table.to_string(), c.name.clone());
        let fill = match c.required && c.default.is_none() {
            true => initial(side, &table, &column),
            false => None,
        };
        let filled = !c.required || c.default.is_some() || fill.is_some();
        let mut out = vec![Statement::NewColumn {
            table: table.clone(),
            definition: ColumnDefinition {
                required: false,
                checks: Vec::new(),
                ..c.clone()
            },
        }];
        out.extend(fill.map(|value| Statement::FillColumn {
            table: table.clone(),
            column: column.clone(),
            value,
        }));
        if c.required {
            out.push(Statement::SetRequired {
                table: table.clone(),
                column: column.clone(),
                required: true,
            });
        }
        let names = match std::ptr::eq(script, self.was) {
            true => &self.names_old,
            false => &self.names_new,
        };
        out.extend(new_checks(names, &table, c));
        if let Some(text) = word_of(script, &table, Some(&column)) {
            out.push(Statement::Describe {
                table,
                column: Some(column),
                text: Some(text),
            });
        }
        (out, filled)
    }

    fn column(
        &mut self,
        old_table: &str,
        table: &str,
        c: Three<'_, ColumnDefinition>,
        others: &mut Vec<(String, String)>,
    ) {
        let Three {
            was: o,
            followed: f,
            will: n,
        } = c;
        let column = n.name.clone();
        let about = |kind: StepKind| MigrationStep {
            column: Some(column.clone()),
            ..step(kind, table)
        };
        // Values with another name, in the order of both.
        let values: Vec<(String, String)> = (stored_values(o).iter())
            .zip(stored_values(f))
            .filter(|(a, b)| *a != *b)
            .map(|(a, b)| (a.clone(), b.clone()))
            .collect();
        if !values.is_empty() {
            let all = |pairs: &[(String, String)]| -> Vec<Statement> {
                (in_order(pairs).into_iter())
                    .map(|(old_value, new_value)| Statement::ReplaceValue {
                        table: table.to_string(),
                        column: column.clone(),
                        array: f.array,
                        old_value,
                        new_value,
                    })
                    .collect()
            };
            let mut says = about(StepKind::ValuesRenamed);
            let told = |part: fn(&(String, String)) -> &String| {
                let all: Vec<&str> = values.iter().map(|v| part(v).as_str()).collect();
                Some(all.join(", "))
            };
            says.old = told(|v| &v.0);
            says.new = told(|v| &v.1);
            let (forward, back) = (all(&values), all(&turned(&values)));
            self.put(Phase::Values, Some(says), forward, back);
        }
        let retyped = (&f.type_name, f.length, f.array) != (&n.type_name, n.length, n.array);
        if retyped {
            self.retype(table, f, n, about(StepKind::TypeChanged));
        }
        let first = attribute(self.of.was, old_table, &o.name);
        self.meaning(table, (first, f, n), about(StepKind::MeaningChanged));
        if f.default != n.default {
            let to = |d: &Option<String>| Statement::SetDefault {
                table: table.to_string(),
                column: column.clone(),
                default: d.clone(),
            };
            self.put(
                Phase::Types,
                None,
                vec![to(&n.default)],
                vec![to(&f.default)],
            );
        }
        if f.required != n.required {
            let to = |required: bool| Statement::SetRequired {
                table: table.to_string(),
                column: column.clone(),
                required,
            };
            let mut says = about(match n.required {
                true => StepKind::ColumnRequired,
                false => StepKind::ColumnOptional,
            });
            if n.required {
                says.question = Some(format!(
                    "which value of \"{column}\" the rows of \"{table}\" without one get"
                ));
            }
            let (forward, back) = (to(n.required), to(f.required));
            self.put(Phase::Required, Some(says), vec![forward], vec![back]);
        }
        let old_names = &self.names_old[&(old_table.to_string(), o.name.clone())];
        let new_names = &self.names_new[&(table.to_string(), column.clone())];
        if f.checks == n.checks && values.is_empty() && !retyped {
            let pairs = old_names.iter().cloned().zip(new_names.iter().cloned());
            others.extend(pairs.filter(|(a, b)| a != b));
        } else if !(o.checks.is_empty() && n.checks.is_empty()) {
            let drop = |table: &str, names: &[String]| -> Vec<Statement> {
                (names.iter())
                    .map(|name| Statement::DropConstraint {
                        table: table.to_string(),
                        constraint: name.clone(),
                    })
                    .collect()
            };
            let gone = drop(old_table, old_names);
            let back_gone = drop(table, new_names);
            let was = new_checks(&self.names_old, old_table, o);
            let will = new_checks(&self.names_new, table, n);
            self.put(Phase::DropChecks, None, gone, was);
            let mut says = about(StepKind::CheckChanged);
            if !n.checks.iter().all(|x| holds_already(&f.checks, x)) {
                says.question = Some(format!(
                    "what becomes of the rows of \"{table}\" whose \"{column}\" is not allowed any more, if there are any"
                ));
            }
            let says = (f.checks != n.checks).then_some(says);
            self.put(Phase::NewChecks, says, will, back_gone);
        }
        let (x, y) = (
            word_of(self.followed, table, Some(&column)),
            word_of(self.will, table, Some(&column)),
        );
        if x != y {
            self.describe(table, Some(&column), x, y);
        }
    }

    fn retype(
        &mut self,
        table: &str,
        f: &ColumnDefinition,
        n: &ColumnDefinition,
        mut says: MigrationStep,
    ) {
        says.old = Some(typed(f));
        says.new = Some(typed(n));
        let change = |to: &ColumnDefinition, conversion: Option<String>| Statement::ChangeType {
            table: table.to_string(),
            column: n.name.clone(),
            type_name: to.type_name.clone(),
            length: to.length,
            array: to.array,
            conversion,
        };
        let stop = |q: &str| Statement::Undecided {
            question: format!("to be decided: {q}"),
        };
        let question = format!(
            "how each \"{}\" of \"{table}\" is converted from {} to {}",
            n.name,
            typed(f),
            typed(n)
        );
        let (forward, back) = (converted(f, n), converted(n, f));
        says.restored = forward.is_ok() && back.is_ok();
        let there = match forward {
            Ok(c) => {
                if !fits(f, n) {
                    says.question = Some(format!(
                        "what becomes of the rows of \"{table}\" whose \"{}\" does not fit {}, if there are any",
                        n.name,
                        typed(n)
                    ));
                }
                change(n, c)
            }
            Err(()) => {
                says.question = Some(question.clone());
                stop(&question)
            }
        };
        let and_back = back.map_or_else(|()| stop(&question), |c| change(f, c));
        self.put(Phase::Types, Some(says), vec![there], vec![and_back]);
    }

    /// The same type, and its values say something else: another unit, or
    /// objects held as JSON whose class has changed.
    fn meaning(
        &mut self,
        table: &str,
        (first, f, n): (Option<&Attribute>, &ColumnDefinition, &ColumnDefinition),
        says: MigrationStep,
    ) {
        let (a, b) = (
            attribute(self.of.followed, table, &f.name),
            attribute(self.of.will, table, &n.name),
        );
        let (Some(first), Some(a), Some(b)) = (first, a, b) else {
            return;
        };
        let unit = |x: &Attribute| (x.unit.as_ref().map(|u| u.name.clone()), x.decimals);
        if unit(a) != unit(b) {
            let question = format!(
                "how each \"{}\" of \"{table}\" is counted in its new unit",
                n.name
            );
            self.undecided(Phase::Types, says, question);
        } else if inside(self.of.was.model, first) != inside(self.of.will.model, b) {
            // By the names of before: what is written holds them.
            let question = format!(
                "how the objects that each \"{}\" of \"{table}\" holds are written now",
                n.name
            );
            self.undecided(Phase::Types, says, question);
        }
    }

    fn references(&mut self) {
        let (was, followed, will) = (self.was, self.followed, self.will);
        let same = |a: &Reference, b: &Reference| {
            (&a.target, &a.target_column, a.cascade, a.index.is_some())
                == (&b.target, &b.target_column, b.cascade, b.index.is_some())
        };
        let gone = |r: &Reference| {
            let mut out = vec![Statement::DropConstraint {
                table: r.table.clone(),
                constraint: r.name.clone(),
            }];
            out.extend(r.index.clone().map(|index| Statement::DropIndex { index }));
            out
        };
        let new = |r: &Reference| {
            vec![Statement::NewReference {
                definition: r.clone(),
            }]
        };
        let mut kept = BTreeSet::new();
        for (o, f) in was.references.iter().zip(&followed.references) {
            let here = |n: &&Reference| (&n.table, &n.column) == (&f.table, &f.column);
            match will.references.iter().find(here).filter(|n| same(f, n)) {
                Some(n) => {
                    kept.insert((&n.table, &n.column));
                    let mut forward = Vec::new();
                    let mut back = Vec::new();
                    let names = |a: &Reference, b: &Reference| Statement::RenameConstraint {
                        table: n.table.clone(),
                        constraint: a.name.clone(),
                        new_name: b.name.clone(),
                    };
                    if o.name != n.name {
                        forward.push(names(o, n));
                        back.push(names(n, o));
                    }
                    if let (Some(a), Some(b)) = (&o.index, &n.index)
                        && a != b
                    {
                        let to = |a: &String, b: &String| Statement::RenameIndex {
                            index: a.clone(),
                            new_name: b.clone(),
                        };
                        forward.push(to(a, b));
                        back.push(to(b, a));
                    }
                    if !forward.is_empty() {
                        self.put(Phase::RenameOthers, None, forward, back);
                    }
                }
                None => self.put(Phase::DropReferences, None, gone(o), new(o)),
            }
        }
        for n in &will.references {
            if !kept.contains(&(&n.table, &n.column)) {
                self.put(Phase::NewReferences, None, new(n), gone(n));
            }
        }
    }

    /// A secret of objects that are there: its hash cannot be made from what
    /// is stored.
    fn secrets(&mut self) {
        let before = &self.of.followed.platform.database;
        let mut asked = Vec::new();
        for s in &self.of.will.platform.database.secrets {
            let new = !before.secrets.iter().any(|x| x.name == s.name);
            let owner = before.tables.iter().any(|t| t.name == s.owner);
            if new && owner && s.required {
                let mut says = step(StepKind::SecretNeeded, &s.owner);
                says.question = Some(format!(
                    "how each row of \"{}\" gets the secret that \"{}\" holds",
                    s.owner, s.name
                ));
                asked.push(says);
            }
        }
        for says in asked {
            self.put(Phase::NewTables, Some(says), Vec::new(), Vec::new());
        }
    }
}

fn owner_check(t: &CreateTable, name: &str) -> Statement {
    Statement::NewOwnerCheck {
        table: t.name.clone(),
        constraint: name.to_string(),
        owners: t.owners.clone(),
    }
}

fn new_checks(
    names: &BTreeMap<(String, String), Vec<String>>,
    table: &str,
    c: &ColumnDefinition,
) -> Vec<Statement> {
    let mine = &names[&(table.to_string(), c.name.clone())];
    (mine.iter().zip(&c.checks))
        .map(|(name, check)| Statement::NewCheck {
            table: table.to_string(),
            constraint: name.clone(),
            definition: check.clone(),
        })
        .collect()
}

fn word_of(s: &Script, table: &str, column: Option<&str>) -> Option<String> {
    let mut all = s.comments.iter();
    all.find(|c| c.table == table && c.column.as_deref() == column)
        .map(|c| c.text.clone())
}

/// The comments of a table and of its columns.
fn words_of(s: &Script, table: &str) -> Vec<Statement> {
    (s.comments.iter())
        .filter(|c| c.table == table)
        .map(|c| Statement::Describe {
            table: c.table.clone(),
            column: c.column.clone(),
            text: Some(c.text.clone()),
        })
        .collect()
}

fn stored_values(c: &ColumnDefinition) -> &[String] {
    (c.checks.iter())
        .find_map(|x| match x {
            Check::ValuesCheck { values, .. } | Check::ArrayValuesCheck { values, .. } => {
                Some(values.as_slice())
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// Whether every row that met the old checks of a column meets this one.
fn holds_already(old: &[Check], new: &Check) -> bool {
    old.iter().any(|o| implies(o, new))
}

fn implies(old: &Check, new: &Check) -> bool {
    match (old, new) {
        (a, b) if a == b => true,
        (Check::ValuesCheck { values: a, .. }, Check::ValuesCheck { values: b, .. })
        | (Check::ArrayValuesCheck { values: a, .. }, Check::ArrayValuesCheck { values: b, .. }) => {
            a.iter().all(|x| b.contains(x))
        }
        (Check::CardinalityCheck { limit: a, .. }, Check::CardinalityCheck { limit: b, .. }) => {
            a <= b
        }
        (Check::FewestCheck { minimum: a, .. }, Check::FewestCheck { minimum: b, .. })
        | (Check::LengthCheck { minimum: a, .. }, Check::LengthCheck { minimum: b, .. }) => a >= b,
        (
            Check::RangeCheck {
                minimum: a,
                maximum: x,
                minimum_excluded: ae,
                maximum_excluded: xe,
                ..
            },
            Check::RangeCheck {
                minimum: b,
                maximum: y,
                minimum_excluded: be,
                maximum_excluded: ye,
                ..
            },
        )
        | (
            Check::ArrayRangeCheck {
                minimum: a,
                maximum: x,
                minimum_excluded: ae,
                maximum_excluded: xe,
                ..
            },
            Check::ArrayRangeCheck {
                minimum: b,
                maximum: y,
                minimum_excluded: be,
                maximum_excluded: ye,
                ..
            },
        ) => (b.is_none() || below(b, a, *be && !ae)) && (y.is_none() || below(x, y, *ye && !xe)),
        _ => false,
    }
}

/// Whether one bound is below the other, or the same and the new one does not
/// leave out a value (`stricter`) that the old one allowed.
fn below(low: &Option<String>, high: &Option<String>, stricter: bool) -> bool {
    let (Some(a), Some(b)) = (low, high) else {
        return false;
    };
    // Two that are written alike are the same; others that are too near to be
    // told apart are taken as narrower.
    match (a.parse::<f64>(), b.parse::<f64>()) {
        _ if a == b => !stricter,
        (Ok(a), Ok(b)) => a < b,
        _ => false,
    }
}

fn typed(c: &ColumnDefinition) -> String {
    let length = c.length.map(|n| format!("({n})")).unwrap_or_default();
    let array = if c.array { "[]" } else { "" };
    format!("{}{length}{array}", c.type_name)
}

fn is_text(c: &ColumnDefinition) -> bool {
    matches!(c.type_name.as_str(), "text" | "varchar")
}

/// Whether every value of the one is a value of the other.
fn fits(a: &ColumnDefinition, b: &ColumnDefinition) -> bool {
    let longer = match (a.length, b.length) {
        (_, None) => true,
        (None, Some(_)) => false,
        (Some(x), Some(y)) => x <= y,
    };
    match is_text(b) {
        true => longer && (is_text(a) || b.length.is_none()),
        false => a.type_name == b.type_name || b.type_name == "numeric",
    }
}

/// How each value becomes one of the other type, as SQL writes it, `None` when
/// PostgreSQL assigns it: always so that a value that does not fit is
/// refused, never cut or rounded. An error: nothing does that.
fn converted(a: &ColumnDefinition, b: &ColumnDefinition) -> Result<Option<String>, ()> {
    let c = quote(&a.name);
    let (x, y) = (a.type_name.as_str(), b.type_name.as_str());
    if a.array != b.array {
        return match b.array && (x == y || is_text(a) && is_text(b)) {
            true => Ok(Some(format!(
                "CASE WHEN {c} IS NULL THEN '{{}}' ELSE ARRAY[{c}] END"
            ))),
            false => Err(()),
        };
    }
    if x == y || is_text(a) && is_text(b) {
        return Ok(None);
    }
    match (x, y) {
        ("bigint", "numeric") => Ok(None),
        _ if a.array || x == "jsonb" || y == "jsonb" => Err(()),
        (_, "text" | "varchar") => Ok(Some(format!("{c}::text"))),
        ("numeric", "bigint") => Ok(Some(format!("trim_scale({c})::text::bigint"))),
        ("text" | "varchar", "bigint" | "numeric" | "uuid") => Ok(Some(format!("{c}::text::{y}"))),
        _ => Err(()),
    }
}

/// The column of a platform, and the attribute it stores.
fn attribute<'a>(s: Side<'a>, table: &str, column: &str) -> Option<&'a Attribute> {
    let t = s
        .platform
        .database
        .tables
        .iter()
        .find(|t| t.name == table)?;
    let c: &Column = t.columns.iter().find(|c| c.name == column)?;
    let id = c.source.as_ref()?;
    let mut all = s.model.classes.iter().flat_map(|c| &c.attrs);
    all.find(|a| a.id == *id)
}

/// The initial value of the attribute of a column, as SQL writes it.
fn initial(s: Side<'_>, table: &str, column: &str) -> Option<String> {
    struct Literals<'a>(&'a Model);
    impl SqlScope for Literals<'_> {
        fn column(&self, _: &str) -> Option<String> {
            None
        }
        fn param(&self, _: &str) -> Option<usize> {
            None
        }
        fn literal(&self, id: &str) -> Option<String> {
            let mut all = self.0.enums.iter().flat_map(|e| &e.literals);
            all.find(|l| l.id == id).map(|l| l.name.clone())
        }
    }
    let a = attribute(s, table, column)?;
    if a.multiplicity.upper != Some(1) {
        return (a.multiplicity.lower == 0).then(|| "'{}'".to_string());
    }
    let value: &Expr = a.initial.as_ref()?;
    condition(value, &Literals(s.model)).ok()
}

/// The classes of the objects that an attribute holds, and of those inside
/// them: what their JSON says, without the descriptions.
fn inside(m: &Model, a: &Attribute) -> Vec<String> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut open: Vec<&str> = class_of(a).into_iter().collect();
    let mut out = Vec::new();
    while let Some(id) = open.pop() {
        if !seen.insert(id) {
            continue;
        }
        for c in m.classes.iter() {
            if c.id == id {
                for x in &c.attrs {
                    if let TypeRef::EnumTypeRef { target } = &x.r#type {
                        let of = m.enums.iter().filter(|e| e.id == *target);
                        let names = of.flat_map(|e| &e.literals).map(|l| l.name.as_str());
                        out.push(format!(
                            "{target}: {}",
                            names.collect::<Vec<_>>().join(", ")
                        ));
                    }
                    out.push(format!(
                        "{}.{} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
                        c.name,
                        x.name,
                        x.r#type,
                        x.multiplicity,
                        x.range,
                        x.length,
                        x.format,
                        x.unit.as_ref().map(|u| &u.name),
                        x.decimals
                    ));
                }
                open.extend(c.attrs.iter().filter_map(class_of));
            } else if c.superclass.as_deref() == Some(id) {
                open.push(&c.id);
            }
        }
    }
    out.sort();
    out
}

fn class_of(a: &Attribute) -> Option<&str> {
    match &a.r#type {
        TypeRef::ClassTypeRef { target } => Some(target),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
