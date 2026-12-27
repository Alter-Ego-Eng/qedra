//! Asking the Lean gate. The gate is a trait: this library runs the
//! `qed-check` program ([`ProcessGate`]); a gate linked into the process
//! would be another implementation (step 60c).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use qed_model::clock::{self, Limit};
use qed_model::ir::{Diagnostic, Model};
use qed_model::lexicon::Lexicon;
use qed_model::{canonical, psm, target};

use crate::generating::Programs;
use crate::{Error, Result, gatefix, limits};

/// What a gate is asked, each about one JSON text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    /// A model's diagnostics.
    Model,
    /// A platform model's.
    Platform,
    /// A target model's.
    Target,
    /// Those of the models of an assembly together (a list of models).
    Assembly,
    /// The preferences of a model on its instances.
    Evaluate,
    /// The diagnostics of the words of the language.
    Language,
    /// Those of a grammar in plain BNF.
    Grammar,
}

impl Question {
    /// The option of `qed-check` that asks it.
    fn option(self) -> Option<&'static str> {
        match self {
            Question::Model => None,
            Question::Platform => Some("--platform"),
            Question::Target => Some("--target"),
            Question::Assembly => Some("--assembly"),
            Question::Evaluate => Some("--evaluate"),
            Question::Language => Some("--language"),
            Question::Grammar => Some("--grammar"),
        }
    }
}

/// A Lean gate that answers questions in JSON.
pub trait Gate: Send + Sync {
    /// Which gate this is, with its version, as results say it.
    fn name(&self) -> String;

    /// The gate's answer about `json`. The work stops when `limit` is over
    /// ([`Error::TimeLimit`]); without a limit it runs to its end.
    fn ask(&self, question: Question, json: &str, limit: Option<&Limit>) -> Result<String>;
}

/// The `qed-check` program, run once for each question.
#[derive(Debug)]
pub struct ProcessGate {
    program: PathBuf,
    name: OnceLock<String>,
}

impl ProcessGate {
    /// The gate at that path.
    pub fn new(program: impl Into<PathBuf>) -> ProcessGate {
        ProcessGate {
            program: program.into(),
            name: OnceLock::new(),
        }
    }

    /// The gate where the `qed` command looks for it: `$QED_CHECK`, the
    /// in-tree build, next to the running program, or on `PATH`.
    pub fn find() -> ProcessGate {
        if let Some(p) = std::env::var_os("QED_CHECK") {
            return ProcessGate::new(p);
        }
        let local = Path::new("lean/.lake/build/bin/qed-check");
        if local.exists() {
            return ProcessGate::new(local);
        }
        // A release archive puts the gate next to qed.
        let beside = std::env::current_exe().ok().and_then(|exe| {
            let p = exe.with_file_name(format!("qed-check{}", std::env::consts::EXE_SUFFIX));
            p.exists().then_some(p)
        });
        ProcessGate::new(beside.unwrap_or_else(|| "qed-check".into()))
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    /// Run the program with these arguments; killed when `limit` is over.
    fn run(&self, args: &[&std::ffi::OsStr], limit: Option<&Limit>) -> Result<Answer> {
        let mut child = Command::new(&self.program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                Error::Gate(format!(
                    "cannot run the Lean gate {}: {e}",
                    self.program.display()
                ))
            })?;
        let mut stderr = child.stderr.take().expect("piped");
        let errors = std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = stderr.read_to_end(&mut out);
            out
        });
        let mut stdout = child.stdout.take().expect("piped");
        let (send, receive) = channel();
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let read = stdout.read_to_end(&mut out).map(|_| out);
            let _ = send.send(read);
        });
        let read = loop {
            // Often enough to see a limit stopped by another thread.
            let wait = limit.map_or(Duration::MAX, |l| {
                let slice = Duration::from_millis(50);
                l.left().map_or(slice, |left| left.min(slice))
            });
            match receive.recv_timeout(wait) {
                Ok(read) => break read,
                Err(RecvTimeoutError::Timeout) if limit.is_some_and(Limit::is_over) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error::TimeLimit);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    break Err(std::io::Error::other("reading its answer failed"));
                }
            }
        };
        let io = |e: std::io::Error| {
            Error::Gate(format!("the Lean gate {}: {e}", self.program.display()))
        };
        let status = child.wait().map_err(io)?;
        Ok(Answer {
            code: status.code(),
            stdout: read.map_err(io)?,
            stderr: errors.join().unwrap_or_default(),
        })
    }
}

struct Answer {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// A question's file, readable by its owner only, removed when dropped.
struct QuestionFile(PathBuf);

impl QuestionFile {
    fn new(json: &str) -> std::io::Result<QuestionFile> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("qed-check-{}-{n}.json", std::process::id()));
        // Left by a process of the same number that was killed.
        let _ = std::fs::remove_file(&path);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path)?;
        let held = QuestionFile(path);
        file.write_all(json.as_bytes())?;
        Ok(held)
    }
}

impl Drop for QuestionFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl Gate for ProcessGate {
    fn name(&self) -> String {
        let name = self.name.get_or_init(|| {
            let limit = Limit::of(Some(Duration::from_secs(5)));
            match self.run(&["--version".as_ref()], Some(&limit)) {
                Ok(a) if a.code == Some(0) => String::from_utf8_lossy(&a.stdout).trim().to_string(),
                // A gate from before it told its version.
                _ => "qed-check".to_string(),
            }
        });
        name.clone()
    }

    fn ask(&self, question: Question, json: &str, limit: Option<&Limit>) -> Result<String> {
        let file = QuestionFile::new(json).map_err(|e| Error::Gate(e.to_string()))?;
        // `--known`: a gate that has the option refuses what it does not know of
        // the model; an older one, which would pass over it, refuses the option.
        let mut args: Vec<&std::ffi::OsStr> = vec!["--known".as_ref()]; // the gate's option, not one of qed's
        args.extend(question.option().map(std::ffi::OsStr::new));
        args.push(file.0.as_os_str());
        let answer = self.run(&args, limit)?;
        if answer.code == Some(2) {
            let said = String::from_utf8_lossy(&answer.stderr);
            if said.starts_with("usage:") {
                return Err(Error::Gate(format!(
                    "the Lean gate {} is older than this qed and would not check all of the model: build both from the same version (`cd lean && lake build`), or name the new one in QED_CHECK",
                    self.program.display()
                )));
            }
            return Err(Error::Gate(format!("the Lean gate failed: {said}")));
        }
        String::from_utf8(answer.stdout).map_err(|e| Error::Gate(e.to_string()))
    }
}

/// What the work is done with, all given by the caller.
#[derive(Clone, Copy)]
pub struct Tools<'a> {
    /// The gate; without one, results say that nothing was checked.
    pub gate: Option<&'a dyn Gate>,
    /// The words the hints for refused phrases are found with.
    pub lexicon: &'a Lexicon,
    /// Keep the gate's own hints, not made concrete (for benchmarks).
    pub generic_hints: bool,
    /// Runs the programs of a profile's `[commands]`; without it, a profile
    /// that has some is refused, and no program runs.
    pub programs: Option<&'a dyn Programs>,
}

impl Tools<'_> {
    /// The gate's answer read as `T`; `None` without a gate.
    pub fn ask<T: serde::de::DeserializeOwned>(
        &self,
        question: Question,
        json: &str,
    ) -> Result<Option<T>> {
        let Some(gate) = self.gate else {
            return Ok(None);
        };
        let answer = gate.ask(question, json, clock::current().as_ref())?;
        serde_json::from_str(&answer)
            .map(Some)
            .map_err(|e| Error::Gate(e.to_string()))
    }

    /// The diagnostics of a model, with concrete hints; `None` without a
    /// gate.
    pub fn model(&self, model: &Model) -> Result<Option<Vec<Diagnostic>>> {
        // The gate reads derived values where they are used; it checks and
        // expands calls of library operations itself.
        limits::growth(model)?;
        let model = &qed_model::lowering::for_gate(model);
        let mut found = self.ask::<Vec<Diagnostic>>(Question::Model, &canonical_text(model)?)?;
        if let Some(diagnostics) = &mut found
            && !self.generic_hints
        {
            gatefix::concrete(&qed_model::nested::flatten(model), diagnostics);
        }
        Ok(found.map(|d| crate::nested::told(model, d)))
    }

    pub fn platform(&self, platform: &psm::Platform) -> Result<Option<Vec<Diagnostic>>> {
        self.ask(Question::Platform, &canonical_text(platform)?)
    }

    pub fn target(&self, target: &target::Target) -> Result<Option<Vec<Diagnostic>>> {
        self.ask(Question::Target, &canonical_text(target)?)
    }
}

/// A value as canonical JSON.
pub(crate) fn canonical_text<T: serde::Serialize>(value: &T) -> Result<String> {
    canonical::to_string(value).map_err(|e| Error::Fault(e.to_string()))
}
