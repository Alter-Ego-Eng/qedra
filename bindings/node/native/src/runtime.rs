//! What the generated binding calls: work on Node's pool of threads, so that
//! the program goes on meanwhile, a way to stop it, and failures as values.
//! Panics, time limits and threads are `qed_core::Library`'s.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use napi::bindgen_prelude::AsyncTask;
use napi::{Env, Status, Task};
use napi_derive::napi;
use qed_core::Workspace;
use qed_core::library::{Failure, FailureKind, Library, Operations as _, Settings};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// What a call gives: the result as JSON, or why there is none.
#[napi(object)]
pub struct Answer {
    pub json: Option<String>,
    /// The kind of the failure, by its name in the model.
    pub failure: Option<String>,
    pub message: Option<String>,
}

/// Stops a call from JavaScript, which has one thread: a call looks at it.
#[napi]
#[derive(Default)]
pub struct Stop {
    asked: Arc<AtomicBool>,
}

#[napi]
impl Stop {
    #[napi(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    #[napi]
    pub fn stop(&self) {
        self.asked.store(true, Ordering::Relaxed);
    }
}

type Work = Box<dyn FnOnce() -> Result<String, Failure> + Send>;

/// A call, done on a thread of Node's pool.
pub struct Call(Option<Work>);

impl Task for Call {
    type Output = Answer;
    type JsValue = Answer;

    fn compute(&mut self) -> napi::Result<Answer> {
        let work = self.0.take();
        let done = work.map_or_else(|| Err(fault("a call runs once")), |work| work());
        Ok(match done {
            Ok(json) => Answer {
                json: Some(json),
                failure: None,
                message: None,
            },
            Err(failure) => Answer {
                json: None,
                failure: Some(name(&failure.kind)),
                message: Some(failure.message),
            },
        })
    }

    fn resolve(&mut self, _: Env, answer: Answer) -> napi::Result<Answer> {
        Ok(answer)
    }
}

fn fault(message: impl ToString) -> Failure {
    Failure {
        kind: FailureKind::Fault,
        message: message.to_string(),
    }
}

fn name(kind: &FailureKind) -> String {
    match serde_json::to_value(kind) {
        Ok(serde_json::Value::String(name)) => name,
        _ => "Fault".to_string(),
    }
}

/// A value of an enumeration, by its name in the model.
pub fn choice<T: DeserializeOwned>(name: &str) -> Result<T, Failure> {
    serde_json::from_value(name.into()).map_err(|e| Failure {
        kind: FailureKind::Misuse,
        message: format!("{name:?} is no value it may have: {e}"),
    })
}

/// A workspace. Whatever is wrong here was given wrong.
pub fn open(texts: HashMap<String, String>, settings: &str) -> napi::Result<Library> {
    quiet_panics();
    let refused = |message: String| napi::Error::new(Status::InvalidArg, message);
    let settings: Settings =
        serde_json::from_str(settings).map_err(|e| refused(format!("the settings: {e}")))?;
    Library::open(Workspace::new(texts), settings).map_err(|f| refused(f.message))
}

pub fn call<T: Serialize + Send>(
    library: &Library,
    stop: &Stop,
    work: impl FnOnce(&Library) -> Result<T, Failure> + Send + 'static,
) -> AsyncTask<Call> {
    let asked = Arc::clone(&stop.asked);
    let library = library.watched(Arc::new(move || asked.load(Ordering::Relaxed)));
    AsyncTask::new(Call(Some(Box::new(move || {
        let result = work(&library)?;
        serde_json::to_string(&result).map_err(fault)
    }))))
}

/// A panic is told as a failure, not on the program's standard error. The
/// hook is this module's own, set once; Rust code of others keeps theirs.
fn quiet_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current();
            if !thread.name().is_some_and(|n| n.starts_with("qed")) {
                before(info);
            }
        }));
    });
}

/// A gate that panics, for the tests: what a fault of qed looks like.
struct Panics;

impl qed_core::Gate for Panics {
    fn name(&self) -> String {
        "panics".into()
    }
    fn ask(
        &self,
        _: qed_core::Question,
        _: &str,
        _: Option<&qed_core::Limit>,
    ) -> qed_core::Result<String> {
        panic!("as asked")
    }
}

/// For the tests: a call whose work panics.
#[napi(js_name = "_panic")]
pub fn panic(stop: &Stop) -> napi::Result<AsyncTask<Call>> {
    quiet_panics();
    let ws = Workspace::new([("m.tuml", "Model M, version 1.\n")]);
    let settings = qed_core::library::settings();
    let library = Library::with_gate(ws, Some(Arc::new(Panics)), settings)
        .map_err(|f| napi::Error::from_reason(f.message))?;
    Ok(call(&library, stop, |library| library.check("m.tuml", &[])))
}
