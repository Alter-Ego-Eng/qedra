//! The unresolved syntax tree the parser produces: documents, declarations,
//! patches and expressions.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ident {
    pub text: String,
    pub pos: Pos,
}

/// A multi-word lowercase name, e.g. `item count`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    pub words: Vec<String>,
    pub pos: Pos,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub name: Ident,
    pub version: i64,
    /// `uses Catalog and Payments`: the models this one depends on.
    pub uses: Vec<Ident>,
    /// `and the library Stripe`: the libraries it uses.
    pub libraries: Vec<Ident>,
    pub description: Option<String>,
    pub decls: Vec<Decl>,
    /// The line each declaration starts on, as parsed (patches that change
    /// `decls` leave it behind): tools that edit a text cut it here, never
    /// where a canonical print would put a declaration.
    pub lines: Vec<u32>,
}

/// What an element defined in code is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeDeclKind {
    Type,
    Operation,
}

/// An enumeration value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiteralDecl {
    pub name: Ident,
    pub description: Option<String>,
    /// `Eco (also called Economy)` (step 37a).
    pub synonyms: Vec<Ident>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decl {
    /// `A text has at most 200 characters unless it says otherwise.` (step
    /// 59): once in a model.
    TextMaximum {
        most: i64,
        pos: Pos,
    },
    /// `A RunId is text written as an uppercase letter then "-" then 2
    /// digits.`: a kind of texts, with a length, a pattern or a mark.
    Format {
        name: Ident,
        /// `, also called FiscalCode,`.
        synonyms: Vec<Ident>,
        length: Option<i64>,
        min_length: Option<i64>,
        pattern: Option<crate::ir::Pattern>,
        mark: Option<Mark>,
        description: Option<String>,
    },
    Enum {
        name: Ident,
        literals: Vec<LiteralDecl>,
        description: Option<String>,
    },
    Class {
        name: Ident,
        /// `, also called Client or Patron,` (step 37a).
        synonyms: Vec<Ident>,
        is_abstract: bool,
        superclass: Option<Ident>,
        attrs: Vec<AttrDecl>,
        description: Option<String>,
        /// `belongs to a Floor or a Wall`: the two classes one of which
        /// owns each object.
        owners: Vec<Ident>,
    },
    Rule {
        name: String,
        name_pos: Pos,
        context: Ident,
        /// `with source (Model)` (step 28c): values the rule relates the
        /// object to.
        params: Vec<ParamDecl>,
        condition: Expr,
        description: Option<String>,
    },
    StateMachine {
        name: Ident,
        context: Ident,
        /// Those inside another one after the machine's own.
        states: Vec<StateDecl>,
        /// `entering Running, …`, `leaving Running, …`.
        actions: Vec<ActionDecl>,
        transitions: Vec<TransitionDecl>,
        description: Option<String>,
    },
    Association {
        name: Ident,
        ends: Vec<EndDecl>,
        /// `- the house contains the spaces`: the association read as a verb.
        readings: Vec<ReadingDecl>,
        description: Option<String>,
    },
    /// `A Basket is defined in code.`, `Operation place order is defined in
    /// code.`: an element known only at the structure level. A symbol that is
    /// not a valid name is written in quotes (`Operation "get_or_create" …`).
    Code {
        kind: CodeDeclKind,
        /// The name as written: a type name, the words of an operation name
        /// joined by spaces, or the quoted symbol.
        name: String,
        quoted: bool,
        pos: Pos,
        description: Option<String>,
        /// `An Attribute is defined in Qed.`: declared by another model,
        /// named here before it is known (step 32a); `None`: in code.
        model: Option<Ident>,
    },
    /// `Operation NAME with P (T) and … gives T [or refuses].`: a bridge,
    /// known only by its contract; with `:` and cases, a library operation.
    Operation {
        name: Name,
        params: Vec<ParamDecl>,
        /// What it gives; named `result`.
        /// (Boxed: a declaration stays small.)
        result: Box<ParamDecl>,
        refuses: bool,
        /// `decreasing the n`: the parameter that decreases at every call
        /// the body makes of the operation itself (step 35b).
        measure: Option<Name>,
        /// `for a CLASS`: an operation of the class's objects (step 35d).
        context: Option<Ident>,
        description: Option<String>,
        cases: Vec<CaseDecl>,
    },
    Query(Box<QueryDecl>),
    Requirement(Box<RequirementDecl>),
    /// `Scenario "NAME" for a CLASS:`, what is given, then its steps, one a
    /// line (step 65h).
    Scenario(Box<ScenarioDecl>),
    /// `Examples of OPERATION:` or `Examples of a KIND:`, then one a line
    /// (step 65k).
    Examples(Box<ExamplesDecl>),
    /// `The NAME of a CLASS is VALUE.`: a derived value.
    Derived {
        name: Name,
        context: Ident,
        value: Expr,
        description: Option<String>,
    },
    /// `The House Home has:` and its values: an object of the model (step
    /// 38a).
    Instance(Box<InstanceDecl>),
    /// `Preference "NAME" for a CLASS:` with its condition, weight,
    /// applicability, conflicts, source and fix (step 49).
    Preference(Box<PreferenceDecl>),
    /// `An Owner is an actor and a kind of Editor, held by:` and who holds
    /// it, one a line (step 36).
    Actor(Box<ActorDecl>),
    /// `An Editor may create, change and delete a Project of its team.`,
    /// `A Viewer may query the team projects.` (step 36).
    Right(Box<RightDecl>),
}

/// `An Owner is an actor and a kind of Editor, held by:` then who holds it,
/// one a line; `A Viewer is an actor.` with no holders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorDecl {
    pub name: Ident,
    /// `and a kind of Editor`.
    pub general: Option<Ident>,
    pub holders: Vec<HolderDecl>,
    pub description: Option<String>,
}

/// `- every caller`, `- the user of a PersonalSpace`, `- the user of each
/// member of the members of a Team such that …`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HolderDecl {
    pub pos: Pos,
    /// The text equal to the caller's identity; none: `every caller`.
    pub attribute: Option<Name>,
    /// `each member of the members`: the element, then the list.
    pub element: Option<Name>,
    pub list: Option<Name>,
    pub class: Option<Ident>,
    pub condition: Option<Expr>,
}

/// `A[n] ACTOR may ACTIONS a CLASS [of its END].` or `A[n] ACTOR may query
/// the QUERY [with the caller as the PARAMETER].`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RightDecl {
    pub actor: Ident,
    /// `create, change and delete`, or the events of a state machine.
    pub actions: Vec<Name>,
    pub class: Option<Ident>,
    /// `of its team`.
    pub owner_end: Option<Name>,
    pub query: Option<Name>,
    /// `with the caller as the wanted`.
    pub caller: Option<Name>,
    pub description: Option<String>,
}

/// `Preference "NAME" for a CLASS:`, its condition, then `- weight N`,
/// `- applies if CONDITION`, `- conflicts with "A" and "B"`, `- source
/// "TEXT"`, `- fix: set the X to V and …`, then its description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreferenceDecl {
    pub name: String,
    pub name_pos: Pos,
    pub context: Ident,
    pub condition: Expr,
    pub weight: Option<(i64, Pos)>,
    pub applies: Option<Expr>,
    pub conflicts: Vec<(String, Pos)>,
    pub source: Option<String>,
    pub fix: Vec<(Name, Expr)>,
    pub description: Option<String>,
}

/// `The CLASS NAME has:` then one value per line (`- plot area: 400`,
/// `- rooms: Galley, Lounge and Den`), or `The CLASS NAME.` with none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceDecl {
    pub name: Ident,
    pub class: Ident,
    pub slots: Vec<SlotDecl>,
    pub description: Option<String>,
}

/// The values written for an attribute or the far end of an association,
/// in the order written: one, or several separated by commas and `and`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotDecl {
    pub name: Name,
    pub values: Vec<Expr>,
}

/// `Requirement "NAME" [for a CLASS][, refining "P" and …]:` then the model
/// elements that meet it, one per line; `.` when nothing meets it yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementDecl {
    pub name: String,
    pub name_pos: Pos,
    /// `for a Pump`: the class whose rules, attributes, states and
    /// transitions the items name.
    pub context: Option<Ident>,
    /// `refining "safe infusion"`: the requirements this one details.
    pub refines: Vec<(String, Pos)>,
    pub items: Vec<TraceItem>,
    pub description: Option<String>,
}

/// `Scenario "NAME" for a CLASS[, checking "R" and …]:`, then `- given the
/// ATTRIBUTE is equal to VALUE and …` and the steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioDecl {
    pub name: String,
    pub name_pos: Pos,
    pub context: Ident,
    /// The requirements it checks.
    pub checking: Vec<(String, Pos)>,
    pub given: Vec<(Name, Expr)>,
    pub steps: Vec<StepDecl>,
    pub description: Option<String>,
}

/// What examples are of: an operation, or a kind of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExamplesOf {
    Operation(Name),
    Format(Ident),
}

impl ExamplesOf {
    /// As it is written after `examples of`.
    pub fn words(&self) -> String {
        match self {
            ExamplesOf::Operation(name) => name.words.join(" "),
            ExamplesOf::Format(kind) => {
                let article = crate::naming::article(&kind.text, false);
                format!("{article} {}", kind.text)
            }
        }
    }

    /// The identifier of the operation or of the kind.
    pub fn id(&self) -> String {
        match self {
            ExamplesOf::Operation(name) => crate::tuml::names::camel(&name.words),
            ExamplesOf::Format(kind) => kind.text.clone(),
        }
    }

    pub fn pos(&self) -> Pos {
        match self {
            ExamplesOf::Operation(name) => name.pos,
            ExamplesOf::Format(kind) => kind.pos,
        }
    }
}

/// `Examples of WHAT[, checking "R" and …]:`, then one a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExamplesDecl {
    pub of: ExamplesOf,
    /// The requirements they check.
    pub checking: Vec<(String, Pos)>,
    pub examples: Vec<ExampleDecl>,
    pub description: Option<String>,
}

/// `with V as the P and …, it gives V`, `it refuses`, `"TEXT" is one`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExampleDecl {
    /// Of a kind of text, the text.
    pub text: Option<(String, Pos)>,
    /// Each parameter and its value, or the values of its list.
    pub args: Vec<(Name, Vec<Expr>)>,
    pub gives: Option<Expr>,
    /// `it refuses`, or `is not one`.
    pub refused: bool,
    pub description: Option<String>,
}

/// `on EVENT with V as the P and …, then it is STATE and CONDITION`, or
/// `after 30 seconds, then it is refused`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepDecl {
    pub event: Name,
    pub after: Option<i64>,
    /// Each parameter and its value.
    pub args: Vec<(Name, Expr)>,
    pub refused: bool,
    pub state: Option<Ident>,
    pub holds: Option<Expr>,
    pub description: Option<String>,
}

/// A model element that meets a requirement, as a requirement names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceItem {
    /// `Pump`: a class, an enumeration or an association.
    Element(Ident),
    /// `the delivered`: an attribute of the requirement's class.
    Attribute(Name),
    /// `Rule "within limit"`.
    Rule(String, Pos),
    /// `State machine Infusion`.
    StateMachine(Ident),
    /// `state Alarm`.
    State(Ident),
    /// `on dose, Running becomes Running`.
    Transition {
        event: Name,
        /// `after 30 seconds`, `when finished`, or a source that stays.
        way: Way,
        source: Ident,
        target: Ident,
        pos: Pos,
    },
    /// `operation median`.
    Operation(Name),
    /// `query high readings`.
    Query(Name),
}

/// `Query NAME [for a CLASS] [with P (T) and …]: RESULT.`: a question about
/// the objects of the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryDecl {
    pub name: Name,
    /// `for a Sampler`: the class whose list is read.
    pub context: Option<Ident>,
    pub params: Vec<ParamDecl>,
    /// `the [distinct] NAME of each …`.
    pub projection: Option<Name>,
    pub distinct: bool,
    /// `each Order`: a finder's class.
    pub selects: Option<Ident>,
    /// `each Part reachable through the components`: the association end
    /// followed again and again from the object of a query for a class.
    pub follows: Option<Name>,
    /// `each reading of the readings`: the element, then the list.
    pub element: Option<Name>,
    pub list: Option<Name>,
    pub condition: Option<Expr>,
    /// `, ordered by the KEY[, highest first]` (step 27): the key, and
    /// whether the highest come first.
    pub ordering: Option<(Name, bool)>,
    /// `, in pages of at most N`.
    pub page: Option<i64>,
    /// `with its run`: the end whose object is given beside each answer.
    pub joined: Option<Name>,
    /// `of the run`, after the key: the end whose object has it.
    pub through: Option<Name>,
    pub description: Option<String>,
}

/// `- VALUE if CONDITION`, `- refuses otherwise`: a case of a library
/// operation's body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseDecl {
    /// `if the e is a Binary [and …]`: the parameter tested, and the kind
    /// it must be for the case to apply (step 35e).
    pub kind: Option<(Name, Ident)>,
    /// None: `otherwise`, or a kind test alone.
    pub condition: Option<Expr>,
    /// None: `refuses`.
    pub result: Option<Expr>,
    pub pos: Pos,
}

/// A patch: changes to one model, written in the same language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    pub model: Ident,
    pub version: i64,
    /// A `>` description after the header: the model's description, set or
    /// replaced (how a patch that creates a model describes it).
    pub description: Option<String>,
    pub ops: Vec<Op>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// `Add:` declarations; merged into existing elements of the same name.
    Add(Vec<Decl>),
    /// `Replace:` declarations; each replaces the existing element of the same name.
    Replace(Vec<Decl>),
    /// `Change:` instances that exist: the values and links listed replace
    /// theirs, the others are kept.
    Change(Vec<Decl>),
    /// `Remove Customer.`: a class (with its rules and state machine), an
    /// enumeration or an association.
    RemoveElement(Ident),
    /// `Remove operation parse level.`
    RemoveOperation(Name),
    /// `Remove query large orders.`
    RemoveQuery(Name),
    /// `Remove requirement "never overdose".`
    RemoveRequirement(String, Pos),
    /// `Remove scenario "a second patch is accepted".`
    RemoveScenario(String, Pos),
    /// `Remove examples of fault margin.`, `Remove examples of a RunId.`
    RemoveExamples(ExamplesOf),
    /// `Remove from an Order:` / `Remove from a Currency:` followed by items.
    RemoveFromType { ty: Ident, items: Vec<TypeItem> },
    /// `Remove from Courtyard:` followed by the values of an instance.
    RemoveFromInstance { instance: Ident, slots: Vec<Name> },
    /// `Remove from state machine Lifecycle for an Order:` followed by items.
    RemoveFromMachine {
        machine: Ident,
        context: Ident,
        items: Vec<MachineItem>,
    },
    /// `Move State, Transition and StateMachine to Machines.` and, for a
    /// new model, its description (step 32b): classes, enumerations and
    /// associations go to another model of the directory, which this one
    /// then uses. It changes two models, so it is a patch of its own.
    Move {
        names: Vec<Ident>,
        to: Ident,
        description: Option<String>,
    },
    /// `Use House.`, `Use House and Payments.`: models of the directory this
    /// one then uses, whose classes it names (instances of another model's
    /// classes, step 38a).
    Use(Vec<Ident>),
    /// `Written against:` and the declarations the other operations name, as
    /// the author of the patch had read them (step 61a); it changes nothing.
    Original(Vec<Decl>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeItem {
    Attribute(Name),
    Rule(String, Pos),
    Literal(Ident),
    StateMachine(Ident),
    /// `- the room`: a derived value of the class.
    Derived(Name),
    /// `- Preference "NAME"`: a preference for the class, written in this
    /// model.
    Preference(String, Pos),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MachineItem {
    /// A state, together with every transition into or out of it.
    State(Ident),
    /// A transition, written as in the model without condition and effects.
    Transition {
        event: Name,
        /// `after 30 seconds`, `when finished`, or a source that stays.
        way: Way,
        source: Ident,
        target: Ident,
        pos: Pos,
    },
    /// `entering Running` or `leaving Running`: what the state does then.
    Action { leaving: bool, state: Ident },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mult {
    One,
    Optional,
    List,
    OneOrMore,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeSpec {
    pub mult: Mult,
    /// `list of at least N`: the fewest elements a list holds.
    pub least: Option<i64>,
    /// `list of at most N`: the most elements a list holds.
    pub max: Option<i64>,
    pub reference: bool,
    pub ty: Ident,
    /// `text of at most N characters`.
    pub length: Option<i64>,
    /// `text of at least N characters`.
    pub min_length: Option<i64>,
    /// `written as a RunId`: the format of a text.
    pub format: Option<Ident>,
    /// `measure in UNIT`: the unit's words.
    pub unit: Option<UnitPhrase>,
    /// `with N decimals`, after the unit.
    pub decimals: Option<u32>,
    /// `email address`: the kind of a text (step 59), whose `ty` is `text`.
    pub kind: Option<Name>,
}

/// `, personal data`, `, secret` or `, not personal data`, last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Personal,
    Secret,
    /// The kind of the value is, the value is not (step 59).
    NotPersonal,
}

/// The unit of a measure as written (`square metres`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitPhrase {
    pub words: Vec<String>,
    pub pos: Pos,
}

/// `from MIN to MAX`, or for a decimal a bound excluded: `greater than MIN
/// and at most MAX`, `at least MIN and less than MAX`, `greater than MIN
/// and less than MAX`; or one bound only: `at least MIN`, `greater than
/// MIN`, `at most MAX`, `less than MAX` (`min` and `max` are then both the
/// bound written).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RangeDecl {
    pub min: i64,
    pub max: i64,
    /// The decimals of a decimal's bounds: `min` and `max` count tenths to
    /// that power (`from 0.05 to 1` is 5 to 100 with 2).
    /// (A byte: the declaration stays as small as before.)
    pub decimals: Option<u8>,
    pub ends: RangeEnds,
    pub pos: Pos,
}

/// The bounds a range leaves out or does not have, in one byte (the
/// declaration stays as small as before).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RangeEnds(u8);

impl RangeEnds {
    const MIN_EXCLUDED: u8 = 1;
    const MAX_EXCLUDED: u8 = 2;
    const NO_MIN: u8 = 4;
    const NO_MAX: u8 = 8;

    /// `min_excluded`: `greater than`; `max_excluded`: `less than`;
    /// `no_min`: `at most`, `less than` alone; `no_max`: `at least`,
    /// `greater than` alone.
    pub fn new(min_excluded: bool, max_excluded: bool, no_min: bool, no_max: bool) -> Self {
        let flag = |on: bool, bit: u8| if on { bit } else { 0 };
        Self(
            flag(min_excluded, Self::MIN_EXCLUDED)
                | flag(max_excluded, Self::MAX_EXCLUDED)
                | flag(no_min, Self::NO_MIN)
                | flag(no_max, Self::NO_MAX),
        )
    }

    pub fn min_excluded(self) -> bool {
        self.0 & Self::MIN_EXCLUDED != 0
    }

    pub fn max_excluded(self) -> bool {
        self.0 & Self::MAX_EXCLUDED != 0
    }

    /// No lower bound (`at most 1`, `less than 1`).
    pub fn no_min(self) -> bool {
        self.0 & Self::NO_MIN != 0
    }

    /// No upper bound (`at least 0`, `greater than 0`).
    pub fn no_max(self) -> bool {
        self.0 & Self::NO_MAX != 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttrDecl {
    pub name: Name,
    /// `, also called mail address` (step 37a).
    pub synonyms: Vec<Name>,
    pub spec: TypeSpec,
    pub range: Option<RangeDecl>,
    /// `initially VALUE`.
    pub initial: Option<Expr>,
    /// `, the caller who creates it`.
    pub creator: bool,
    /// `, personal data` or `, secret` (step 58).
    pub mark: Option<Mark>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamDecl {
    pub name: Name,
    /// `email address`: the kind of a text (step 59), whose `ty` is `text`.
    pub kind: Option<Name>,
    /// `, personal data`, last.
    pub mark: Option<Mark>,
    pub ty: Ident,
    pub range: Option<RangeDecl>,
    /// `text of at most N characters`.
    pub length: Option<i64>,
    /// `text of at least N characters`.
    pub min_length: Option<i64>,
    /// `written as a RunId`: the format of a text.
    pub format: Option<Ident>,
    /// `list of at least N and at most M ...`: operations only.
    pub fewest: Option<i64>,
    /// `list of at most N ...`: operations only.
    pub capacity: Option<i64>,
    /// `measure in UNIT`: the unit's words.
    pub unit: Option<UnitPhrase>,
    /// `with N decimals`, after the unit.
    pub decimals: Option<u32>,
}

/// `set the TARGET to the result of OPERATION with (ARG, …) [or refuse]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallDecl {
    pub target: Name,
    pub operation: Name,
    pub args: Vec<Expr>,
    pub refuse: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateDecl {
    pub name: Ident,
    pub initial: bool,
    pub is_final: bool,
    pub description: Option<String>,
    /// `Running (also called Active)` (step 37a).
    pub synonyms: Vec<Ident>,
    /// `inside Running: …`: the state it is inside of (step 42a).
    pub container: Option<Ident>,
}

/// `entering STATE, EFFECTS` or `leaving STATE, EFFECTS` (step 42a).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionDecl {
    pub leaving: bool,
    pub state: Ident,
    pub effects: Vec<(Name, Expr)>,
    pub updates: Vec<(Name, Option<Expr>)>,
    /// Refused when names are resolved: a call belongs to a transition.
    pub calls: Vec<CallDecl>,
    pub pos: Pos,
    pub description: Option<String>,
}

impl ActionDecl {
    /// `entering Running`: what tells it from the others.
    pub fn words(&self) -> String {
        action_words(self.leaving, &self.state.text)
    }
}

/// `entering Running` or `leaving Running`.
pub fn action_words(leaving: bool, state: &str) -> String {
    format!("{} {state}", if leaving { "leaving" } else { "entering" })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionDecl {
    pub event: Name,
    /// `after 30 seconds, …`: a timed transition, its milliseconds; its
    /// event is `time passes`.
    pub after: Option<i64>,
    /// `when finished, …`; its event is `finished`.
    pub completion: bool,
    pub params: Vec<ParamDecl>,
    pub source: Ident,
    /// `Running stays …`: the source is not left.
    pub stays: bool,
    /// The source itself when it stays and nothing inside it changes.
    pub target: Ident,
    pub guard: Option<Expr>,
    pub effects: Vec<(Name, Expr)>,
    /// `add VALUE to the LIST` (a value) and `clear the LIST` (none).
    pub updates: Vec<(Name, Option<Expr>)>,
    /// `set the X to the result of …`.
    pub calls: Vec<CallDecl>,
    /// `, afterwards CONDITION`: the postcondition.
    pub afterwards: Option<Expr>,
    pub pos: Pos,
    pub description: Option<String>,
}

impl TransitionDecl {
    pub fn way(&self) -> Way {
        Way {
            after: self.after,
            completion: self.completion,
            stays: self.stays,
        }
    }
}
/// `the house stands on the parcel`: the words after `the`, split into the
/// subject end, the verb and the object end when names are resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadingDecl {
    pub words: Vec<String>,
    pub pos: Pos,
}

/// A relative clause after an object's name, with a declared verb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rel {
    /// `that the house stands on`: the words after `that the`, the subject's
    /// name then the verb, split when names are resolved.
    Object(Vec<String>, Pos),
    /// `that contains the space`: the verb, then the object's name.
    Subject(Vec<String>, Name),
    /// `that is contained by the house` (step 37h): the participle and the
    /// rest of the verb, then the subject's name.
    Passive(Vec<String>, Name),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndDecl {
    pub name: Name,
    pub mult: Mult,
    pub participant: Ident,
    pub description: Option<String>,
    /// `- spaces, also called rooms: list of Space` (step 37a).
    pub synonyms: Vec<Name>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Plus,
    Minus,
    Times,
    Eq,
    Ne,
    Gt,
    Lt,
    Ge,
    Le,
    /// `is before`: of two moments or two dates.
    Before,
    /// `is after`.
    After,
    And,
    Or,
    /// `/` in a formula (step 57).
    Divide,
    /// `^` or a superscript exponent in a formula.
    Raise,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    /// A value written as a formula (step 57): `the torque · the speed`.
    Formula(Box<Expr>),
    /// A function of a formula and its arguments: `√(…)`, `|…|`, `⌊…⌋`,
    /// `min(…, …)`.
    Apply(crate::ir::Function, Vec<Expr>, Pos),
    Number(String, Pos),
    Text(String),
    Bool(bool),
    /// An enumeration value such as `EUR`.
    Upper(Ident),
    /// `the <name>`: an attribute or an event parameter.
    The(Name),
    /// `the <name> before the event`: an attribute's value before the event,
    /// in a postcondition.
    Before(Name),
    Negative(Box<Expr>),
    Not(Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// `the number of the LIST`.
    Count(Name),
    /// `the sum of the LIST`.
    Sum(Name),
    /// `the largest of the readings` (true) or `the smallest of …` (false).
    Extreme(bool, Name),
    /// `the first of the readings` (true) or `the last of …` (false), step
    /// 27; `the first of the pair` is an attribute `first` of an object when
    /// the name is not a list (the resolver decides).
    EndOf(bool, Name),
    /// `the source of the transition`: an attribute of an object reached
    /// from this one.
    Member(Name, Box<Expr>),
    /// `the length of VALUE`.
    Length(Box<Expr>),
    /// `TEXT contains PART`.
    Contains(Box<Expr>, Box<Expr>),
    /// `the upper of the multiplicity is absent` (false) or `… is present`.
    Presence(Box<Expr>, bool),
    /// `the name starts with a capital letter`, `… has only letters and digits`.
    TextTest(Box<Expr>, crate::ir::TextShape),
    /// `the elevation is a ListedElevation`: the kind of the object a value
    /// holds (step 58).
    KindTest(Box<Expr>, Ident),
    /// `VALUE is reachable from ORIGIN through the EDGES from the SOURCE to
    /// the TARGET`.
    Reachable(Box<Expr>, Box<Expr>, Name, Name, Name),
    /// `no two LIST [such that FILTER] have the same KEY [and the same …]`;
    /// each key is a path of names, the attribute first (31a).
    Distinct(Name, Option<Box<Expr>>, Vec<Vec<Name>>),
    /// `VALUE are distinct`: the lists the value collects (`the ids of the
    /// literals of the enums`, joined by `followed by`) hold no value twice
    /// (step 28c). The resolver reads the value as lists.
    AreDistinct(Box<Expr>),
    /// `VALUE is one of THE …` with a single value after `one of` (step
    /// 28c): the value is equal to it, or, when it collects lists from an
    /// object (`the ids of the classes of the source followed by …`), one of
    /// the values collected. The resolver decides by the names; `true` when
    /// negated (`is not one of`).
    IsOneOf(Box<Expr>, Box<Expr>, bool),
    /// `BASE to the power of EXPONENT` (step 28c); the resolver accepts the
    /// base 2 only.
    Power(Box<Expr>, Box<Expr>, Pos),
    /// `the width in millimetres`: a measure in another unit.
    Convert(Box<Expr>, UnitPhrase),
    /// `1.8 square metres`: a number written with its unit (step 49).
    Quantity(String, Pos, UnitPhrase),
    /// `the parcel that the house stands on`: the object at an end of an
    /// association, named by a declared verb.
    Relative(Name, Rel),
    /// `for each space that the house contains, …` (true) and `there is a
    /// space that the house contains such that …` (false).
    Each(bool, Name, Rel, Box<Expr>),
    /// `the doses is empty` (true) or `… is not empty` (false): a list
    /// without elements or a text without characters (step 29e).
    Empty(Box<Expr>, bool),
    /// `its NAME`: the NAME of the element of the innermost quantifier, or
    /// the object's own NAME when there is none (step 29e).
    Its(Name),
    /// `there is a VAR of the LIST such that CONDITION`. An empty LIST is
    /// the list whose elements are VARs (`some state is final`, step 29e).
    Exists(Name, Name, Box<Expr>),
    /// `for each VAR of the LIST, CONDITION`.
    ForAll(Name, Name, Box<Expr>),
    /// `for each end of the ends of the association, …` (true) or `there is
    /// an end of the ends of the association such that …` (false).
    ElementsOf(bool, Name, Name, Box<Expr>, Box<Expr>),
    /// `(VALUE if CONDITION, otherwise VALUE)`: the condition, the chosen
    /// value, the other.
    Choice(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `the result of OPERATION [with (ARG, …)]`: the value of a library
    /// operation (step 35d).
    Invoke(Name, Vec<Expr>),
    /// `(starting at START, the VAR becomes STEP until CONDITION, at most N
    /// times)`: a value computed in rounds (step 35c).
    Repeat(Name, Box<Expr>, Box<Expr>, Box<Expr>, i64),
    /// `(the sum, for each VAR of the LIST, of VALUE)`: a sum over a list
    /// (step 35c).
    Accumulate(Name, Name, Box<Expr>),
    /// `TEXT followed by TEXT` (step 35e).
    Concat(Box<Expr>, Box<Expr>),
    /// `the characters START to END of TEXT`, or `the character AT of TEXT`
    /// with START and END both AT (step 35e).
    Slice(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `the lowercase of TEXT` (step 35e).
    Lowercase(Box<Expr>),
    /// `(the concatenation, for each character VAR at position INDEX of
    /// TEXT, of VALUE)` (step 35e).
    Spell(Name, Name, Box<Expr>, Box<Expr>),
    /// `for each VAR and the next VAR of the LIST, CONDITION`: the element
    /// and the next one's name (`next VAR`), the list (step 28c).
    Consecutive(Name, Name, Name, Box<Expr>),
    /// `for each word VAR of TEXT, CONDITION` (true) or `there is a word VAR
    /// of TEXT such that CONDITION` (false), step 28c.
    EachWord(bool, Name, Box<Expr>, Box<Expr>),
}
