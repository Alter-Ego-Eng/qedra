//! qed for a program that takes models from outside (step 60a): the
//! operations of `model/self/library.tuml` on a workspace of texts. Each
//! call works on a thread of its own with a large stack, under a time limit;
//! a panic ends that thread and becomes a failure.
//!
//! What the time limit stops: the caller has its answer when the time is
//! over, whatever the work does; the gate, a process, is killed then; the
//! transformations (lowering, most generators) and the reports of problems
//! look at the clock as they go, and every command does between its parts.
//! What it cannot stop is one part of the work that does not look, such as
//! the reading of one text: it runs to its end on its thread, unheard, which
//! the limits on size and nesting keep bounded.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use qed_mda::Profile;
use qed_model::clock::{self, Limit, Stopped};
use qed_model::lexicon::Lexicon;
pub use qed_model::library::*;
use qed_model::tuml;
use serde_json::{Value, json};

use crate::comparing::After;
use crate::contract::Run;
use crate::evaluating::{self, Prepared};
use crate::found::{self, Found};
use crate::gate::{Gate, ProcessGate, Tools, canonical_text};
use crate::reading::Content;
use crate::{
    Error, Workspace, applying, checking, contract, generating, inquiring, limits, merging, reading,
};

mod changing;
#[cfg(feature = "records")]
mod data;
#[cfg(not(feature = "records"))]
#[path = "library/no_data.rs"]
mod data;
/// The trait of the operations, generated from `model/self/library.tuml`:
/// an operation missing here, or of another shape, does not compile.
#[path = "../../../generated/self/rust/operations.rs"]
mod operations;
pub use operations::{Operations, settings};

/// The stack of a call: more than the deepest sentence and the deepest value
/// the limits allow take. Only what is used of it takes memory.
const STACK: usize = 256 << 20;

/// Asked now and then while a call works: whether to stop it.
pub type Watch = Arc<dyn Fn() -> bool + Send + Sync>;

/// A workspace of named texts, with the operations of [`Operations`].
/// Cloning it is cheap, and its calls may run on many threads at once.
#[derive(Clone)]
pub struct Library {
    workspace: Workspace,
    gate: Option<Arc<dyn Gate>>,
    settings: Settings,
    watch: Option<Watch>,
    /// The models ready to be evaluated, by name: read and checked once, as
    /// the texts never change.
    prepared: Arc<Mutex<BTreeMap<String, Arc<Prepared>>>>,
    /// The data files read, once each.
    #[cfg(feature = "records")]
    data: Arc<Mutex<data::Read>>,
}

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Library")
            .field("texts", &self.workspace.texts().count())
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

fn misuse(message: impl Into<String>) -> Failure {
    Failure {
        kind: FailureKind::Misuse,
        message: message.into(),
    }
}

/// qed's own lexicon. The word table `QED_LEXICON` names is the command's.
fn lexicon() -> &'static Lexicon {
    static LEXICON: OnceLock<Lexicon> = OnceLock::new();
    LEXICON.get_or_init(|| Lexicon::default().with_own().with_verbs())
}

impl Library {
    /// The library on these texts. The gate is the program the settings
    /// name, or the one found as the command finds it.
    pub fn open(workspace: Workspace, settings: Settings) -> Result<Library, Failure> {
        let gate: Option<Arc<dyn Gate>> = match (&settings.gate, settings.gateless) {
            (Some(_), true) => return Err(misuse("a gate is named, and `gateless` asks for none")),
            (None, true) => None,
            (Some(path), false) => Some(Arc::new(ProcessGate::new(path))),
            (None, false) => Some(Arc::new(ProcessGate::find())),
        };
        Library::with_gate(workspace, gate, settings)
    }

    /// The library with a gate of the caller's.
    pub fn with_gate(
        workspace: Workspace,
        gate: Option<Arc<dyn Gate>>,
        settings: Settings,
    ) -> Result<Library, Failure> {
        for (name, value, most) in [
            ("milliseconds", settings.milliseconds, 86_400_000),
            ("text_bytes", settings.text_bytes, 1 << 26),
            ("total_bytes", settings.total_bytes, 1 << 30),
            ("nesting", settings.nesting, 1000),
            ("steps", settings.steps, 1_000_000_000),
        ] {
            if !(1..=most).contains(&value) {
                return Err(misuse(format!("{name} is {value}, not from 1 to {most}")));
            }
        }
        Ok(Library {
            workspace,
            gate,
            settings,
            watch: None,
            prepared: Arc::default(),
            #[cfg(feature = "records")]
            data: Arc::default(),
        })
    }

    /// The same library, whose calls stop when `watch` answers that they
    /// must; it is asked on the caller's thread, some ten times a second.
    pub fn watched(&self, watch: Watch) -> Library {
        Library {
            watch: Some(watch),
            ..self.clone()
        }
    }

    /// Do `work` on a thread of its own, under the limits.
    fn call<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Workspace, &Tools<'_>) -> crate::Result<T> + Send + 'static,
    ) -> Result<crate::Result<T>, Failure> {
        let limit = Limit::of(Some(Duration::from_millis(
            self.settings.milliseconds.unsigned_abs(),
        )));
        let (send, receive) = channel();
        let (workspace, gate, inner) = (self.workspace.clone(), self.gate.clone(), limit.clone());
        std::thread::Builder::new()
            .name("qed".into())
            .stack_size(STACK)
            .spawn(move || {
                let tools = Tools {
                    gate: gate.as_deref(),
                    lexicon: lexicon(),
                    generic_hints: false,
                    programs: None,
                };
                let work =
                    AssertUnwindSafe(|| clock::under(Some(inner), || work(&workspace, &tools)));
                let _ = send.send(catch_unwind(work));
            })
            .map_err(|e| Failure {
                kind: FailureKind::Fault,
                message: format!("cannot start a thread: {e}"),
            })?;
        let over = || Failure {
            kind: FailureKind::TimeLimit,
            message: format!(
                "the call took more than {} milliseconds",
                self.settings.milliseconds
            ),
        };
        let done = loop {
            let slice = Duration::from_millis(100);
            let left = limit.left().unwrap_or(slice);
            match receive.recv_timeout(left.min(slice)) {
                Ok(done) => break done,
                Err(RecvTimeoutError::Timeout) => {
                    if limit.is_over() {
                        return Err(over());
                    }
                    if self.watch.as_ref().is_some_and(|w| w()) {
                        limit.stop();
                        return Err(Failure {
                            kind: FailureKind::TimeLimit,
                            message: "the call was stopped".into(),
                        });
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(Failure {
                        kind: FailureKind::Fault,
                        message: "the call ended without a result".into(),
                    });
                }
            }
        };
        match done {
            Ok(Err(Error::TimeLimit)) => Err(over()),
            Ok(Err(Error::Misuse(m))) => Err(misuse(m)),
            Ok(Err(Error::Gate(message))) => Err(Failure {
                kind: FailureKind::GateFailed,
                message,
            }),
            Ok(Err(Error::Fault(message))) => Err(Failure {
                kind: FailureKind::Fault,
                message,
            }),
            Ok(result) => Ok(result),
            Err(p) if p.is::<Stopped>() => Err(over()),
            Err(p) => {
                let said = p
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| p.downcast_ref::<&str>().copied())
                    .unwrap_or("no message");
                Err(Failure {
                    kind: FailureKind::Fault,
                    message: format!("qed panicked, please report it: {said}"),
                })
            }
        }
    }

    /// [`Library::call`] once the texts are within the limits of size, and
    /// those given with the call, each by what problems call it.
    fn sized<T: Send + 'static>(
        &self,
        given: &[(&'static str, &str)],
        work: impl FnOnce(&Workspace, &Tools<'_>) -> crate::Result<T> + Send + 'static,
    ) -> Result<crate::Result<T>, Failure> {
        let given: Vec<(&str, usize)> = given.iter().map(|(n, t)| (*n, t.len())).collect();
        let (text, total) = (
            self.settings.text_bytes.unsigned_abs(),
            self.settings.total_bytes.unsigned_abs(),
        );
        self.call(move |ws, tools| {
            let texts = ws.texts().map(|(n, t)| (n, t.len()));
            let mut all = 0;
            for (name, size) in texts.chain(given.iter().copied()) {
                let size = size as u64;
                all += size;
                if size > text {
                    return Err(Error::unread(format!(
                        "{name} has {size} bytes, more than the {text} a text may have"
                    )));
                }
            }
            if all > total {
                return Err(Error::unread(format!(
                    "the texts have {all} bytes together, more than the {total} they may have"
                )));
            }
            work(ws, tools)
        })
    }

    /// [`Library::sized`] once no sentence nests too deep either.
    fn read<T: Send + 'static>(
        &self,
        given: &[(&'static str, &str)],
        work: impl FnOnce(&Workspace, &Tools<'_>) -> crate::Result<T> + Send + 'static,
    ) -> Result<crate::Result<T>, Failure> {
        let sizes = given;
        let given: Vec<(&str, String)> =
            given.iter().map(|(n, t)| (*n, (*t).to_string())).collect();
        let nesting = usize::try_from(self.settings.nesting).unwrap_or(1);
        self.sized(sizes, move |ws, tools| {
            let texts = ws
                .texts()
                .chain(given.iter().map(|(n, t)| (*n, t.as_str())));
            for (name, t) in texts {
                if name.ends_with(".tuml") || given.iter().any(|(n, _)| *n == name) {
                    clock::look();
                    limits::nesting(name, t, name == PATCH, nesting)?;
                }
            }
            work(ws, tools)
        })
    }
}

/// What a problem in a patch calls its text.
const PATCH: &str = "patch";

/// The contract's problems as the results hold them.
pub(crate) fn problems(list: Vec<Value>) -> crate::Result<Vec<Problem>> {
    list.into_iter()
        .map(|mut p| {
            // The library's own names of the severities.
            let severity = match p["severity"].as_str() {
                Some("warning") => "Warning",
                _ => "Error",
            };
            p["severity"] = json!(severity);
            serde_json::from_value(p).map_err(|e| Error::Fault(e.to_string()))
        })
        .collect()
}

/// A verdict, the gate that gave it and the problems.
struct Judged {
    verdict: Verdict,
    gate: Option<String>,
    problems: Vec<Problem>,
}

/// The name of qed's own check of transformations, which the Lean gate does
/// not read.
const ITSELF: &str = concat!("qed ", env!("CARGO_PKG_VERSION"));

fn judged(found: &Found, tools: &Tools<'_>) -> crate::Result<Judged> {
    let gate = match (found.asked, tools.gate) {
        (found::Asked::Answered, Some(g)) => Some(g.name()),
        _ => None,
    };
    Ok(Judged {
        verdict: match (found.no_error(), &gate) {
            (false, _) => Verdict::Fails,
            (true, Some(_)) => Verdict::Passes,
            (true, None) => Verdict::NotChecked,
        },
        gate,
        problems: problems(contract::normalised(found.problems(tools.lexicon)))?,
    })
}

/// The result of a command whose texts cannot be used, as JSON, and its
/// problems.
fn refused(run: &Run, list: Vec<Value>) -> crate::Result<(String, Vec<Problem>)> {
    let json = run.render(Value::Array(list.clone()));
    Ok((json, problems(list)?))
}

/// A failure while a refusal is put into words is a fault.
fn or_fault<T>(result: crate::Result<T>) -> Result<T, Failure> {
    result.map_err(|e| Failure {
        kind: FailureKind::Fault,
        message: e.to_string(),
    })
}

fn document(metamodel: Metamodel, value: &impl serde::Serialize) -> crate::Result<Document> {
    Ok(Document {
        metamodel,
        json: canonical_text(value)?,
    })
}

/// The profile of that name, or of the text at that path.
fn profile(ws: &Workspace, name: &str) -> crate::Result<Profile> {
    if name.ends_with(".toml") {
        ws.profile_at(name)
    } else {
        ws.profile(name)
    }
}

/// Each with the name its diagnostics carry, as `qed check` calls it.
fn profiles(ws: &Workspace, names: &[String]) -> crate::Result<Vec<(String, Profile)>> {
    names
        .iter()
        .map(|n| {
            let p = profile(ws, n)?;
            let label = if n.ends_with(".toml") { &p.name } else { n };
            Ok((label.clone(), p))
        })
        .collect()
}

fn checked(c: &checking::Checked, tools: &Tools<'_>) -> crate::Result<Checked> {
    let mut j = judged(&c.found, tools)?;
    if c.found.asked == found::Asked::Not && c.found.no_error() {
        (j.verdict, j.gate) = (Verdict::Passes, Some(ITSELF.to_string()));
    }
    Ok(Checked {
        verdict: j.verdict,
        gate: j.gate,
        problems: j.problems,
        evaluations: c
            .evaluations
            .iter()
            .map(|e| Evaluation {
                class_name: e.class.clone(),
                element: e.element.clone(),
                instance: e.instance.clone(),
                preference: e.preference.clone(),
                outcome: e.result.clone(),
                weight: e.weight,
                fix: e.fix.clone(),
            })
            .collect(),
        json: c.render(crate::report::Format::Json, tools),
    })
}

fn text_files(texts: &[(String, String)]) -> Vec<TextFile> {
    texts
        .iter()
        .map(|(path, text)| TextFile {
            path: path.clone(),
            text: text.clone(),
        })
        .collect()
}

impl Library {
    fn check_with(
        &self,
        name: &str,
        work: impl FnOnce(&Workspace, &Tools<'_>) -> crate::Result<checking::Checked> + Send + 'static,
    ) -> Result<Checked, Failure> {
        match self.read(&[], move |ws, tools| checked(&work(ws, tools)?, tools))? {
            Err(Error::Refused { problems, .. }) => {
                let (json, problems) = or_fault(refused(&Run::new("check", name), problems))?;
                Ok(Checked {
                    verdict: Verdict::Fails,
                    gate: None,
                    problems,
                    evaluations: Vec::new(),
                    json,
                })
            }
            done => or_fault(done),
        }
    }

    /// A text made from a model's.
    fn made(
        &self,
        work: impl FnOnce(&Workspace, &Tools<'_>) -> crate::Result<String> + Send + 'static,
    ) -> Result<Formatted, Failure> {
        match self.read(&[], work)? {
            Err(Error::Refused { problems: p, .. }) => Ok(Formatted {
                text: None,
                problems: or_fault(problems(p))?,
            }),
            done => Ok(Formatted {
                text: Some(or_fault(done)?),
                problems: Vec::new(),
            }),
        }
    }

    fn lowered(
        &self,
        work: impl FnOnce(&Workspace, &Tools<'_>) -> crate::Result<Lowered> + Send + 'static,
    ) -> Result<Lowered, Failure> {
        match self.read(&[], work)? {
            Err(Error::Refused { problems: p, .. }) => Ok(Lowered {
                verdict: Verdict::Fails,
                gate: None,
                problems: or_fault(problems(p))?,
                content: None,
            }),
            done => or_fault(done),
        }
    }

    fn patched<T: Send + 'static>(
        &self,
        file: &str,
        patch: &str,
        options: applying::Options,
        then: impl FnOnce(applying::Applied, Vec<Correction>, &Tools<'_>) -> crate::Result<T>
        + Send
        + 'static,
    ) -> Result<crate::Result<T>, Failure> {
        let (file, text) = (file.to_string(), patch.to_string());
        self.read(&[(PATCH, patch)], move |ws, tools| {
            let mut notes = applying::Notes::default();
            let done = applying::apply(ws, &file, (PATCH, &text), options, tools, &mut notes)?;
            let corrections = notes
                .corrections
                .into_iter()
                .map(|c| Correction {
                    title: c.title,
                    line: c.line.into(),
                    column: c.column.into(),
                })
                .collect();
            then(done, corrections, tools)
        })
    }
}

impl Operations for Library {
    fn diff(&self, file: &str, text: &str) -> Result<Compared, Failure> {
        self.compared(file, ("text", text), |t| After::Text(t))
    }

    fn diff_patch(&self, file: &str, patch: &str, fix: bool) -> Result<Compared, Failure> {
        self.compared(file, (PATCH, patch), move |p| After::Patch(PATCH, p, fix))
    }

    fn ask(&self, file: &str, question: &str, limit: i64) -> Result<Asked, Failure> {
        self.asked(file, question, limit)
    }

    fn apply_all(&self, file: &str, patches: &[String], fix: bool) -> Result<AppliedAll, Failure> {
        self.applied_all(file, patches, fix)
    }

    fn rebase(&self, file: &str, patch: &str, base: &str) -> Result<Rebased, Failure> {
        self.rebased(file, patch, base)
    }

    fn parse(&self, file: &str) -> Result<Parsed, Failure> {
        let name = file.to_string();
        let done = self.read(&[], move |ws, tools| {
            let p = reading::parse(ws, &name)?;
            let content = match &p.content {
                None => None,
                Some(Content::Model(m)) => Some(document(Metamodel::Qed, m)?),
                Some(Content::Target(t)) => Some(document(Metamodel::Target, t)?),
                Some(Content::Transformation(t)) => Some(document(Metamodel::Transformation, t)?),
            };
            Ok(Parsed {
                reads: content.is_some(),
                problems: judged(&p.found, tools)?.problems,
                content,
                json: contract::text(&p.found.result(&p.run, tools.lexicon)),
            })
        })?;
        match done {
            Err(Error::Refused { problems, .. }) => {
                let (json, problems) = or_fault(refused(&Run::new("parse", file), problems))?;
                Ok(Parsed {
                    reads: false,
                    problems,
                    content: None,
                    json,
                })
            }
            done => or_fault(done),
        }
    }

    fn fmt(&self, file: &str, canonical: bool) -> Result<Formatted, Failure> {
        let file = file.to_string();
        self.made(move |ws, tools| reading::format(ws, &file, canonical, tools))
    }

    fn check(&self, file: &str, names: &[String]) -> Result<Checked, Failure> {
        let (name, names) = (file.to_string(), names.to_vec());
        self.check_with(file, move |ws, tools| {
            checking::check(ws, &name, &profiles(ws, &names)?, tools)
        })
    }

    fn check_all(&self, names: &[String]) -> Result<Checked, Failure> {
        let names = names.to_vec();
        self.check_with(".", move |ws, tools| {
            let files: BTreeSet<String> = ws
                .texts()
                .filter(|(n, _)| n.ends_with(".tuml"))
                .map(|(n, _)| n.to_string())
                .collect();
            let files: Vec<String> = files.into_iter().collect();
            checking::check_together(ws, ".", &files, &profiles(ws, &names)?, tools)
        })
    }

    fn apply(&self, file: &str, patch: &str, fix: bool) -> Result<Applied, Failure> {
        let options = applying::Options {
            fix,
            ..applying::Options::default()
        };
        let done = self.patched(file, patch, options, |a, corrections, tools| {
            let j = judged(&a.found, tools)?;
            Ok(Applied {
                verdict: j.verdict,
                gate: j.gate,
                problems: j.problems,
                text: a.texts.first().map(|(_, t)| t.clone()),
                texts: text_files(&a.texts),
                model: match &a.model {
                    Some(m) => Some(document(Metamodel::Qed, m)?),
                    None => None,
                },
                corrections,
                conflicts: a.conflicts.clone(),
                patch: a.patch.clone(),
                json: a.render(crate::report::Format::Json, tools),
            })
        })?;
        match done {
            Err(Error::Refused { problems, .. }) => {
                let (json, problems) = or_fault(refused(&Run::new("apply", file), problems))?;
                Ok(Applied {
                    verdict: Verdict::Fails,
                    gate: None,
                    problems,
                    text: None,
                    texts: Vec::new(),
                    model: None,
                    corrections: Vec::new(),
                    conflicts: Vec::new(),
                    patch: None,
                    json,
                })
            }
            done => or_fault(done),
        }
    }

    fn merge(
        &self,
        file: &str,
        base: &str,
        theirs: &str,
        takes: &[String],
    ) -> Result<Merged, Failure> {
        let takes = merging::takes(takes.iter().map(String::as_str)).map_err(misuse)?;
        let given = [("base", base), ("theirs", theirs)];
        let (name, base, theirs) = (file.to_string(), base.to_string(), theirs.to_string());
        let done = self.read(&given, move |ws, tools| {
            let ours = ws.text(&name)?;
            let m = merging::merge(ws, &name, [&base, &ours, &theirs], &takes, tools)?;
            let j = judged(&m.found, tools)?;
            Ok(Merged {
                verdict: j.verdict,
                gate: j.gate,
                problems: j.problems,
                text: Some(m.text.clone()),
                model: match &m.model {
                    Some(m) => Some(document(Metamodel::Qed, m)?),
                    None => None,
                },
                conflicts: m.conflicts.clone(),
                surprising: m.surprising.clone(),
                notes: m.notes.clone(),
                json: m.render(crate::report::Format::Json, tools),
            })
        })?;
        match done {
            Err(Error::Refused { problems, .. }) => {
                let (json, problems) = or_fault(refused(&Run::new("merge", file), problems))?;
                Ok(Merged {
                    verdict: Verdict::Fails,
                    gate: None,
                    problems,
                    text: None,
                    model: None,
                    conflicts: Vec::new(),
                    surprising: Vec::new(),
                    notes: Vec::new(),
                    json,
                })
            }
            done => or_fault(done),
        }
    }

    fn review(&self, file: &str, patch: &str, fix: bool) -> Result<Reviewed, Failure> {
        let options = applying::Options {
            fix,
            review: true,
            base: None,
        };
        let done = self.patched(file, patch, options, |a, _, tools| {
            let j = judged(&a.found, tools)?;
            Ok(Reviewed {
                verdict: j.verdict,
                gate: j.gate,
                problems: j.problems,
                page: a.page,
            })
        })?;
        match done {
            Err(Error::Refused { problems: p, .. }) => Ok(Reviewed {
                verdict: Verdict::Fails,
                gate: None,
                problems: or_fault(problems(p))?,
                page: None,
            }),
            done => or_fault(done),
        }
    }

    fn ir_lower(&self, file: &str) -> Result<Lowered, Failure> {
        let file = file.to_string();
        self.lowered(move |ws, _| {
            Ok(Lowered {
                verdict: Verdict::NotChecked,
                gate: None,
                problems: Vec::new(),
                content: Some(document(Metamodel::Qed, &reading::lower(ws, &file)?)?),
            })
        })
    }

    fn lower(&self, file: &str, name: &str) -> Result<Lowered, Failure> {
        let (file, name) = (file.to_string(), name.to_string());
        self.lowered(move |ws, tools| {
            let l = generating::lower(ws, &file, &profile(ws, &name)?, tools)?;
            let j = judged(&l.found, tools)?;
            Ok(Lowered {
                verdict: j.verdict,
                gate: j.gate,
                problems: j.problems,
                content: match &l.platform {
                    Some(p) => Some(document(Metamodel::Platform, p)?),
                    None => None,
                },
            })
        })
    }

    fn generate(&self, file: &str, name: &str) -> Result<Generated, Failure> {
        let (file, name) = (file.to_string(), name.to_string());
        let done = self.read(&[], move |ws, tools| {
            let p = profile(ws, &name)?;
            if p.output.is_some() {
                return Err(Error::Misuse(format!(
                    "profile `{}` generates from its own models",
                    p.name
                )));
            }
            let mut g = generating::generate(ws, &p, Some(&file), tools)?;
            if let Some(e) = g.failed {
                return Err(e);
            }
            // What the command says on its standard error.
            let warnings = std::mem::take(&mut g.warnings);
            let locations = warnings.iter().map(|_| None);
            g.found.locations.extend(locations);
            g.found.diagnostics.extend(warnings);
            let j = judged(&g.found, tools)?;
            let mut files = Vec::new();
            for (cartridge, made) in g.files {
                for (path, bytes) in made {
                    files.push(TextFile {
                        path: format!("{cartridge}/{path}"),
                        text: String::from_utf8(bytes).map_err(|e| Error::Fault(e.to_string()))?,
                    });
                }
            }
            Ok(Generated {
                verdict: j.verdict,
                gate: j.gate,
                problems: j.problems,
                files,
            })
        })?;
        match done {
            Err(Error::Refused { problems: p, .. }) => Ok(Generated {
                verdict: Verdict::Fails,
                gate: None,
                problems: or_fault(problems(p))?,
                files: Vec::new(),
            }),
            done => or_fault(done),
        }
    }

    fn render(&self, file: &str) -> Result<Formatted, Failure> {
        let file = file.to_string();
        self.made(move |ws, _| reading::render(ws, &file))
    }

    fn read_data(&self, file: &str, grammar: &str, metamodel: &str) -> Result<DataRead, Failure> {
        self.data_read([file, grammar, metamodel], None)
    }

    fn read_records(
        &self,
        file: &str,
        grammar: &str,
        metamodel: &str,
        ids: &[String],
    ) -> Result<DataRead, Failure> {
        self.data_read([file, grammar, metamodel], Some(ids.to_vec()))
    }

    fn edit_data(
        &self,
        file: &str,
        grammar: &str,
        metamodel: &str,
        edits: &str,
    ) -> Result<DataEdited, Failure> {
        self.data_edited([file, grammar, metamodel], edits)
    }

    fn context(&self, file: &str, detail: Detail) -> Result<Formatted, Failure> {
        let file = file.to_string();
        let detail = match detail {
            Detail::Structure => tuml::Detail::Structure,
            Detail::Summary => tuml::Detail::Summary,
            Detail::Full => tuml::Detail::Full,
        };
        self.made(move |ws, _| reading::context(ws, &file, detail))
    }

    fn evaluate(
        &self,
        file: &str,
        facts: &str,
        closed: bool,
        personal: bool,
    ) -> Result<Evaluated, Failure> {
        let (name, facts) = (file.to_string(), facts.to_string());
        let options = qed_evaluate::Options {
            steps: self.settings.steps.unsigned_abs(),
            personal,
        };
        let done = self.prepared(file, move |model, tools| {
            let e = evaluating::evaluate(model, &facts, closed, options)?;
            let j = judged(&model.found, tools)?;
            let json = e.render(model, &name, crate::report::Format::Json, tools)?;
            Ok(Evaluated {
                verdict: j.verdict,
                gate: j.gate,
                problems: j.problems,
                misfits: e.misfits,
                judgements: e.judgements,
                json,
            })
        })?;
        unread(done, "evaluate", file, |problems, json| Evaluated {
            verdict: Verdict::Fails,
            gate: None,
            problems,
            misfits: Vec::new(),
            judgements: Vec::new(),
            json,
        })
    }

    fn inquire(&self, file: &str, facts: &str, closed: bool) -> Result<Inquired, Failure> {
        let (name, facts) = (file.to_string(), facts.to_string());
        let options = qed_evaluate::Options {
            steps: self.settings.steps.unsigned_abs(),
            personal: false,
        };
        let done = self.prepared(file, move |model, tools| {
            let i = inquiring::inquire(model, &facts, closed, options)?;
            let j = judged(&model.found, tools)?;
            let json = i.render(model, &name, crate::report::Format::Json, tools)?;
            Ok(Inquired {
                verdict: j.verdict,
                gate: j.gate,
                problems: j.problems,
                misfits: i.misfits,
                inquiries: i.waited.inquiries,
                others: i.waited.others,
                json,
            })
        })?;
        unread(done, "ask-for", file, |problems, json| Inquired {
            verdict: Verdict::Fails,
            gate: None,
            problems,
            misfits: Vec::new(),
            inquiries: Vec::new(),
            others: Vec::new(),
            json,
        })
    }

    fn answer(
        &self,
        file: &str,
        class_name: &str,
        feature: &str,
        text: &str,
    ) -> Result<Answered, Failure> {
        let [name, class, feature, text] =
            [file, class_name, feature, text].map(ToString::to_string);
        let done = self.prepared(file, move |model, tools| {
            let read = inquiring::answer(model, &class, &feature, &text);
            let j = judged(&model.found, tools)?;
            let json = inquiring::render(&read, model, &name, crate::report::Format::Json, tools)?;
            let (answer, refusal) = match read {
                Some(Ok(a)) => (Some(a), None),
                Some(Err(why)) => (None, Some(why)),
                None => (None, None),
            };
            let (fact, said) = answer.map(|a| (a.fact, a.said)).unzip();
            Ok(Answered {
                verdict: j.verdict,
                gate: j.gate,
                problems: j.problems,
                fact,
                said,
                refusal,
                json,
            })
        })?;
        unread(done, "read-answer", file, |problems, json| Answered {
            verdict: Verdict::Fails,
            gate: None,
            problems,
            fact: None,
            said: None,
            refusal: None,
            json,
        })
    }
}

impl Library {
    /// Work on the model of that name, read and checked at the first call.
    fn prepared<T: Send + 'static>(
        &self,
        file: &str,
        work: impl FnOnce(&Prepared, &Tools<'_>) -> crate::Result<T> + Send + 'static,
    ) -> Result<crate::Result<T>, Failure> {
        let (name, prepared) = (file.to_string(), Arc::clone(&self.prepared));
        // A call that panicked holds nothing half made: a model is put here
        // once it is ready.
        let ready = |m: &Mutex<BTreeMap<String, Arc<Prepared>>>, name: &str| {
            let map = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            map.get(name).cloned()
        };
        let work = move |ws: &Workspace, tools: &Tools<'_>| {
            let model = match ready(&prepared, &name) {
                Some(model) => model,
                None => {
                    let model = Arc::new(evaluating::prepare(ws, &name, tools)?);
                    let mut map = prepared
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    map.insert(name.clone(), Arc::clone(&model));
                    model
                }
            };
            clock::look();
            work(&model, tools)
        };
        // The texts were read within the limits when the model was.
        if ready(&self.prepared, file).is_some() {
            self.call(work)
        } else {
            self.read(&[], work)
        }
    }
}

/// What was done with a model, or a result with what is wrong with its text.
fn unread<T>(
    done: crate::Result<T>,
    command: &str,
    file: &str,
    fails: impl FnOnce(Vec<Problem>, String) -> T,
) -> Result<T, Failure> {
    match done {
        Err(Error::Refused { problems, .. }) => {
            let (json, problems) = or_fault(refused(&Run::new(command, file), problems))?;
            Ok(fails(problems, json))
        }
        done => or_fault(done),
    }
}
