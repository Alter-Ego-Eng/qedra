//! Questions asked of a model in qed's controlled language, and their
//! answers (roadmap step 55): `qed ask MODEL "Which rules read the floor of
//! a Classroom?"`. Deterministic, without an LLM: the same model and
//! question always give the same answer.
//!
//! A question is read by the parser compiled from its printing grammar
//! (`model/grammar/question.print.ebnf`), its condition by the model's own
//! parser. An answer is an object of `model/self/answers.tuml`, written by
//! `model/grammar/answer.print.ebnf` and read back by the same grammar; what
//! it quotes is the model's text, by position.
//!
//! One engine for two levels. A condition on the objects a model writes is
//! evaluated by the Lean gate's evaluator of instances (`qed-check
//! --evaluate`), as a preference that asks it, so an answer means what the
//! gate means. A condition on the model's elements (`Which Transition is
//! such that the guard is absent?`) is the same question one level up: the
//! model is written as instances of qed's metamodel ([`objects`]) and the
//! same evaluator reads them. Questions about what names an element are a
//! query over the metamodel's references ([`references`]).
//!
//! This crate reads no file and runs no process: the caller gives the texts
//! and the evaluator.

use qed_model::answers::Answer;
use qed_model::ir::Model;
use qed_model::tuml::{Error, question};

mod about;
mod answering;
mod correct;
mod forms;
mod happening;
mod objects;
mod references;
mod subject;

pub use forms::forms;
pub use objects::Evaluation;
pub use references::{Naming, namings};
pub use subject::{Source, Subject};

/// Evaluates every preference of a model on every instance of its class, as
/// `qed-check --evaluate` does: the gate's evaluator.
pub type Evaluate<'a> = dyn Fn(&Model) -> Result<Vec<Evaluation>, String> + 'a;

/// How many findings an answer lists when the caller does not say.
pub const LIMIT: usize = 20;

/// A question answered.
#[derive(Debug, Clone)]
pub struct Answered {
    /// The question in its canonical form.
    pub question: String,
    /// What was corrected in it, in order.
    pub corrections: Vec<String>,
    pub answer: Answer,
}

/// A question that is not answered, and why.
#[derive(Debug, Clone)]
pub struct Refused {
    /// The question, with the corrections made before it was refused.
    pub question: String,
    /// What is wrong, and where in the question.
    pub error: Box<Error>,
    /// The nearest forms a question may have, when it has none.
    pub forms: Vec<String>,
    /// Whether the question is at fault; else the evaluation failed.
    pub fault: bool,
}

/// What stops an answer.
pub(crate) enum Stop {
    /// Something in the question.
    Question(Error),
    /// The evaluator, or the model.
    Failed(String),
}

impl From<Error> for Stop {
    fn from(e: Error) -> Self {
        Stop::Question(e)
    }
}

/// Answers `text`, asked of `subject`. A question that is almost right is
/// corrected, and its answer says how it was read; any other is refused with
/// what was expected and the nearest forms.
pub fn ask(
    subject: &Subject,
    text: &str,
    limit: usize,
    evaluate: &Evaluate,
) -> Result<Answered, Refused> {
    let mut asked = text.trim().to_string();
    let mut corrections = Vec::new();
    let refuse = |question: &str, error: Error, forms: Vec<String>, fault: bool| Refused {
        question: question.to_string(),
        forms,
        error: Box::new(error),
        fault,
    };
    if let Err(e) = question::within_limits(&asked) {
        return Err(Refused {
            question: String::new(),
            error: Box::new(e),
            forms: Vec::new(),
            fault: true,
        });
    }
    // Every question ends so: what is wrong before it is found first.
    if !asked.ends_with('?') {
        asked.push('?');
        corrections.push("insert \"?\"".to_string());
    }
    loop {
        // A question of a known form with a wrong name needs the names, not
        // the forms.
        let mut formed = true;
        let stop = match question::read(&asked) {
            Ok(read) => match answering::answer(subject, read, limit, evaluate) {
                Ok((question, mut answer)) => {
                    if question != text.trim() {
                        answer.question = Some(question.clone());
                    }
                    return Ok(Answered {
                        question,
                        corrections,
                        answer,
                    });
                }
                Err(stop) => stop,
            },
            Err(e) => {
                formed = false;
                Stop::Question(e)
            }
        };
        let error = match stop {
            Stop::Question(e) => e,
            Stop::Failed(why) => {
                return Err(refuse(
                    &asked,
                    subject::error_at_start(why),
                    Vec::new(),
                    false,
                ));
            }
        };
        match correct::correct(subject, &asked, &error) {
            Some((next, title)) if corrections.len() < correct::MOST => {
                corrections.push(title);
                asked = next;
            }
            _ => {
                let forms = if formed {
                    Vec::new()
                } else {
                    forms::nearest(&asked)
                };
                return Err(refuse(&asked, error, forms, true));
            }
        }
    }
}

/// The answer as text, as `model/grammar/answer.print.ebnf` writes it.
pub fn text(answer: &Answer) -> Result<String, String> {
    qed_model::answer_printer::print(answer)
        .ok_or_else(|| "the answer cannot be written by its grammar".to_string())
}

/// Reads an answer back from its text.
pub fn read_answer(text: &str) -> Result<Answer, Error> {
    question::read_answer(text)
}

/// What a question may go on with after `text`: words and symbols in
/// quotes, and the kinds of names the model could give.
pub fn goes_on(text: &str) -> Vec<String> {
    use qed_model::tuml::Expected;
    question::goes_on(text)
        .iter()
        .map(|e| match e {
            Expected::Word(w) => format!("\"{w}\""),
            Expected::Symbol(s) => format!("\"{s}\""),
            Expected::Upper(w) | Expected::Name(w) => w.clone(),
            Expected::End => "the end of the question".into(),
        })
        .collect()
}
