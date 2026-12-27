//! Patch sources for the change loop (`qed change`): where patches come
//! from. A source proposes a whole patch for a requested change; the harness
//! parses it, applies it to the model, runs the Lean gate, and, if the patch is
//! refused, hands every problem back as feedback for the next round.
//!
//! - [`FileSource`]: a fixed sequence of patch files, one per round. It
//!   replays recorded sessions deterministically (golden tests, benchmarks).
//! - [`CommandSource`]: any program that reads a JSON request on standard
//!   input and writes a patch on standard output (an agent, a script, a CLI
//!   of an LLM provider).
//! - [`ClaudeSource`] (feature `claude`): the Claude Messages API.
//!
//! Sources only ever produce patch text. They never touch the model file or
//! generated code: the harness is the only writer, and only after the gate
//! passes.

use std::fmt;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde::Serialize;

#[cfg(feature = "claude")]
pub mod claude;
mod prompt;

#[cfg(feature = "claude")]
pub use claude::ClaudeSource;
pub use prompt::{feedback_message, first_message, system_prompt};

/// What a source is asked for in one round.
#[derive(Debug, Clone, Serialize)]
pub struct Request<'a> {
    /// 1 for the first proposal, then 2, 3, ... after each refusal.
    pub round: u32,
    /// The change asked for, in the user's words.
    pub change: &'a str,
    /// The model, in canonical `.tuml` text.
    pub model: &'a str,
    /// The patch grammar (EBNF), with the model's own names as vocabulary.
    pub grammar: &'a str,
    /// The JSON Schema of an answer, with the same names, for a service that
    /// holds an LLM to a schema only.
    pub schema: &'a str,
    /// Why the previous proposal was refused (round 2 and later).
    pub feedback: Option<&'a str>,
}

/// Tokens used by an LLM source for one proposal, when it reports them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_input_tokens: u64,
    pub cache_creation_input_tokens: u64,
}

/// A proposed patch, or the refusal given instead (step 63b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub patch: String,
    pub usage: Option<Usage>,
}

#[derive(Debug)]
pub struct SourceError(pub String);

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SourceError {}

impl From<std::io::Error> for SourceError {
    fn from(e: std::io::Error) -> Self {
        SourceError(e.to_string())
    }
}

/// Something that proposes patches for a requested change.
pub trait PatchSource {
    /// The next proposal, or `None` when the source has nothing more to offer.
    fn propose(&mut self, request: &Request<'_>) -> Result<Option<Proposal>, SourceError>;
}

/// The answer in a reply, a patch or a refusal, without the free text before
/// it or the Markdown fence around it: one definition with the exported
/// grammars ([`qed_model::tuml::reply`]).
pub fn extract_patch(reply: &str) -> String {
    qed_model::tuml::reply::extract(reply)
}

/// A fixed sequence of patch files, one per round.
pub struct FileSource {
    paths: std::vec::IntoIter<PathBuf>,
}

impl FileSource {
    pub fn new(paths: impl IntoIterator<Item = impl Into<PathBuf>>) -> Self {
        Self {
            paths: paths
                .into_iter()
                .map(Into::into)
                .collect::<Vec<_>>()
                .into_iter(),
        }
    }
}

impl PatchSource for FileSource {
    fn propose(&mut self, _: &Request<'_>) -> Result<Option<Proposal>, SourceError> {
        let Some(path) = self.paths.next() else {
            return Ok(None);
        };
        let patch = std::fs::read_to_string(&path)
            .map_err(|e| SourceError(format!("{}: {e}", path.display())))?;
        Ok(Some(Proposal { patch, usage: None }))
    }
}

/// An earlier round, as given to a command.
#[derive(Debug, Clone, Serialize)]
struct Attempt {
    patch: String,
    feedback: String,
}

/// What a command reads on standard input: the request, the earlier rounds of
/// this session, and the prompt qed would send to an LLM (so a command can be
/// a thin wrapper around any provider's CLI).
#[derive(Serialize)]
struct CommandInput<'a> {
    #[serde(flatten)]
    request: &'a Request<'a>,
    history: &'a [Attempt],
    system: String,
    messages: Vec<String>,
}

/// A program run once per round through `sh -c`: the JSON request on standard
/// input, the patch on standard output.
pub struct CommandSource {
    command: String,
    history: Vec<Attempt>,
    last: Option<String>,
}

impl CommandSource {
    pub fn new(command: impl Into<String>) -> Self {
        Self {
            command: command.into(),
            history: Vec::new(),
            last: None,
        }
    }
}

impl PatchSource for CommandSource {
    fn propose(&mut self, request: &Request<'_>) -> Result<Option<Proposal>, SourceError> {
        if let (Some(patch), Some(feedback)) = (self.last.take(), request.feedback) {
            self.history.push(Attempt {
                patch,
                feedback: feedback.to_string(),
            });
        }
        let mut messages = vec![first_message(request.model, request.change)];
        for a in &self.history {
            messages.push(a.patch.clone());
            messages.push(feedback_message(&a.feedback));
        }
        let input = serde_json::to_string(&CommandInput {
            request,
            history: &self.history,
            system: system_prompt(request.grammar),
            messages,
        })
        .map_err(|e| SourceError(e.to_string()))?;
        let mut child = Command::new("sh")
            .arg("-c")
            .arg(&self.command)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| SourceError(format!("cannot run `{}`: {e}", self.command)))?;
        let mut stdin = child.stdin.take().expect("stdin is piped");
        // Written beside: a command may answer before it has read all, and one
        // that does not read its input has said all it needs to. If it could
        // not go on without it, its exit status says so.
        std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let output = child.wait_with_output()?;
        if !output.status.success() {
            return Err(SourceError(format!(
                "`{}` failed ({})",
                self.command, output.status
            )));
        }
        let reply = String::from_utf8(output.stdout)
            .map_err(|_| SourceError(format!("`{}` wrote invalid UTF-8", self.command)))?;
        if reply.trim().is_empty() {
            return Ok(None);
        }
        let patch = extract_patch(&reply);
        self.last = Some(patch.clone());
        Ok(Some(Proposal { patch, usage: None }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_a_fenced_patch_after_prose() {
        let reply = "Here is the patch:\n\n```tpatch\nPatch for Shop, version 1.\n\nRemove Customer.\n```\n\nThis removes it.";
        assert_eq!(
            extract_patch(reply),
            "Patch for Shop, version 1.\n\nRemove Customer.\n"
        );
    }

    #[test]
    fn an_answer_as_json_is_taken_out_of_a_reply() {
        let json = "{\n  \"refusal\": null,\n  \"patch\": {\"model\": \"Shop\"}\n}\n";
        assert_eq!(extract_patch(json), json);
        let reply = format!("Here it is:\n```json\n{json}```\nPatch for you {{}}.");
        assert_eq!(extract_patch(&reply), json);
        assert_eq!(extract_patch("{\"patch\": {\"mo"), "{\"patch\": {\"mo\n");
        let words = "Patch for Shop, version 1.\n\nAdd:\n  {\n";
        assert_eq!(extract_patch(words), words);
    }

    #[test]
    fn keeps_a_plain_patch_as_it_is() {
        let p = "Patch for Shop, version 1.\n\nRemove Customer.\n";
        assert_eq!(extract_patch(p), p);
    }

    #[test]
    fn files_are_proposed_in_order_then_none() {
        let dir = std::env::temp_dir().join(format!("qed-adapters-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("1.tpatch"), dir.join("2.tpatch"));
        std::fs::write(&a, "one").unwrap();
        std::fs::write(&b, "two").unwrap();
        let mut s = FileSource::new([&a, &b]);
        let r = Request {
            round: 1,
            change: "",
            model: "",
            grammar: "",
            schema: "",
            feedback: None,
        };
        assert_eq!(s.propose(&r).unwrap().unwrap().patch, "one");
        assert_eq!(s.propose(&r).unwrap().unwrap().patch, "two");
        assert!(s.propose(&r).unwrap().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_command_gets_the_history_and_its_reply_is_extracted() {
        // The command echoes the number of earlier attempts it was given.
        let mut s = CommandSource::new(
            "python3 -c 'import json,sys; r=json.load(sys.stdin); print(\"```\\nPatch for M, version 1.\\n\\nRemove A%d.\\n```\" % len(r[\"history\"]))'",
        );
        let mut r = Request {
            round: 1,
            change: "remove A",
            model: "Model M, version 1.\n",
            grammar: "patch = ... ;",
            schema: "{}",
            feedback: None,
        };
        assert_eq!(
            s.propose(&r).unwrap().unwrap().patch,
            "Patch for M, version 1.\n\nRemove A0.\n"
        );
        r.round = 2;
        r.feedback = Some("no class A0");
        assert_eq!(
            s.propose(&r).unwrap().unwrap().patch,
            "Patch for M, version 1.\n\nRemove A1.\n"
        );
    }

    #[test]
    fn a_command_need_not_read_what_it_is_given() {
        // More than a pipe holds, both ways.
        let model = "x".repeat(300_000);
        let r = Request {
            round: 1,
            change: "",
            model: &model,
            grammar: "",
            schema: "",
            feedback: None,
        };
        let patch = "Patch for M, version 1.\n\nRemove A.\n";
        for command in [
            // It closes its input at once.
            "exec <&-; sleep 0.1; printf 'Patch for M, version 1.\\n\\nRemove A.\\n'",
            // It writes much before it reads.
            "head -c 300000 /dev/zero | tr '\\0' x; printf '\\nPatch for M, version 1.\\n\\nRemove A.\\n'; cat >/dev/null",
        ] {
            let mut s = CommandSource::new(command);
            assert_eq!(s.propose(&r).unwrap().unwrap().patch, patch, "{command}");
        }
    }
}
