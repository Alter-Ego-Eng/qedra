//! The parts of a model a compiled parser read, made into the syntax tree
//! ([`Made`]), with the checks that need a whole part.

use super::super::formats::Bounds;
use super::super::machines::{finished, time_passes};
use super::super::*;
use super::{Made, Reader};
use crate::model_parser::{
    ActionLineParts, ActorDeclarationParts, AssociationDeclarationParts, AttributeLineParts,
    CaseLineParts, ClassDeclarationParts, CodeDeclarationParts, DerivedDeclarationParts,
    DocumentParts, EffectKind, EffectParts, EndLineParts, EnumerationParts, EnumerationValueParts,
    ExampleLineParts, ExampleValueTextParts, ExamplesDeclarationParts, FormatDeclarationParts,
    GivenTextParts, HeadParts, HolderLineParts, InstanceDeclarationParts,
    OperationDeclarationParts, ParameterTextParts, PreferenceDeclarationParts,
    QueryDeclarationParts, ReadingLineParts, RequirementDeclarationParts, RightDeclarationParts,
    RuleDeclarationParts, ScenarioDeclarationParts, SlotLineParts, StateGroupParts, StateLineParts,
    StateMachineDeclarationParts, StepLineParts, TextMaximumParts, TransitionLineParts,
};

/// What a compiled parser always reads before it makes a part.
const READ: &str = "a part every reading fills";

/// The head of a model, as it was read.
impl Made for HeadParts {
    type Object = Self;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Self, Error> {
        Ok(self)
    }
}

impl Made for DocumentParts {
    type Object = Document;
    #[inline]
    fn made(self, r: &mut Reader, _: Pos) -> Result<Document, Error> {
        let head = self.head.expect(READ);
        let (uses, libraries) = head.uses_list.unwrap_or_default();
        Ok(Document {
            name: head.name.expect(READ),
            version: head.version.expect(READ),
            uses,
            libraries,
            description: head.description,
            decls: self.blocks,
            lines: std::mem::take(&mut r.lines),
        })
    }
}

impl Made for TextMaximumParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, pos: Pos) -> Result<Decl, Error> {
        Ok(Decl::TextMaximum {
            most: self.length.expect(READ),
            pos,
        })
    }
}

impl Made for CodeDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        let (name, quoted, pos) = self.code.expect(READ);
        let model = self.place.flatten();
        if let (true, Some(model)) = (quoted, &model) {
            // A symbol in quotes is code's: no model declares it.
            return Err(Error::at(
                model.pos,
                format!("expected \"code\", found \"{}\"", model.text),
            ));
        }
        Ok(Decl::Code {
            kind: if self.operation {
                CodeDeclKind::Operation
            } else {
                CodeDeclKind::Type
            },
            name,
            quoted,
            pos,
            description: self.description,
            model,
        })
    }
}

impl Made for EnumerationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        Ok(Decl::Enum {
            name: self.name.expect(READ),
            literals: self.values,
            description: self.description,
        })
    }
}

impl Made for EnumerationValueParts {
    type Object = LiteralDecl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<LiteralDecl, Error> {
        Ok(LiteralDecl {
            name: self.name.expect(READ),
            description: self.description,
            synonyms: self.other_names,
        })
    }
}

/// A kind of texts says at least one of a length, a pattern and a mark.
impl Made for FormatDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, r: &mut Reader, _: Pos) -> Result<Decl, Error> {
        let mark = mark(self.personal, self.secret, false);
        let length = self.format_length.unwrap_or(Bounds {
            least: None,
            most: None,
        });
        if mark.is_none()
            && self.pattern.is_none()
            && length.least.is_none()
            && length.most.is_none()
        {
            let end = (0..r.i)
                .rev()
                .find(|i| r.tokens[*i].tok == Tok::Period)
                .unwrap_or(r.i);
            let mut e = Error::at(
                r.tokens[end].pos,
                "expected \"written as\", a length (\"of at most 80 characters\") or a mark (\", personal data\"), found \".\"",
            );
            e.expected = vec![
                Expected::Word("of".into()),
                Expected::Word("written".into()),
                Expected::Symbol(","),
            ];
            return Err(e);
        }
        Ok(Decl::Format {
            name: self.name.expect(READ),
            synonyms: self.other_names,
            length: length.most,
            min_length: length.least,
            pattern: self.pattern,
            mark,
            description: self.description,
        })
    }
}

impl Made for ActorDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        Ok(Decl::Actor(Box::new(ActorDecl {
            name: self.name.expect(READ),
            general: self.general,
            holders: self.holders,
            description: self.description,
        })))
    }
}

impl Made for HolderLineParts {
    type Object = HolderDecl;
    #[inline]
    fn made(self, _: &mut Reader, pos: Pos) -> Result<HolderDecl, Error> {
        Ok(HolderDecl {
            pos,
            attribute: self.attribute,
            element: self.element,
            list: self.list,
            class: self.class_name,
            condition: self.condition,
        })
    }
}

impl Made for RightDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        Ok(Decl::Right(Box::new(RightDecl {
            actor: self.actor.expect(READ),
            actions: self.actions,
            class: self.class_name,
            owner_end: self.owner_end,
            query: self.query,
            caller: self.caller,
            description: self.description,
        })))
    }
}

impl Made for ClassDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        Ok(Decl::Class {
            name: self.name.expect(READ),
            synonyms: self.other_names,
            is_abstract: self.r#abstract,
            superclass: self.general,
            attrs: self.attributes,
            description: self.description,
            owners: self.owners,
        })
    }
}

/// `, personal data`, `, secret` or `, not personal data`.
fn mark(personal: bool, secret: bool, unmarked: bool) -> Option<Mark> {
    if personal {
        Some(Mark::Personal)
    } else if secret {
        Some(Mark::Secret)
    } else {
        unmarked.then_some(Mark::NotPersonal)
    }
}

impl Made for AttributeLineParts {
    type Object = AttrDecl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<AttrDecl, Error> {
        let (spec, range) = self.attribute_type.expect(READ);
        Ok(AttrDecl {
            name: self.name.expect(READ),
            synonyms: self.other_names,
            spec,
            range,
            initial: self.initial,
            creator: self.creator,
            mark: mark(self.personal, self.secret, self.unmarked),
            description: self.description,
        })
    }
}

impl Made for DerivedDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        Ok(Decl::Derived {
            name: self.name.expect(READ),
            context: self.class_name.expect(READ),
            value: self.value.expect(READ),
            description: self.description,
        })
    }
}

impl Made for RuleDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        let (name, name_pos) = self.name.expect(READ);
        Ok(Decl::Rule {
            name,
            name_pos,
            context: self.class_name.expect(READ),
            params: self.params,
            condition: self.condition.expect(READ),
            description: self.description,
        })
    }
}

impl Made for ParameterTextParts {
    type Object = ParamDecl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<ParamDecl, Error> {
        let mut param = self.value_type.or(self.list_type).expect(READ);
        param.name = self.name.expect(READ);
        Ok(param)
    }
}

impl Made for OperationDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        Ok(Decl::Operation {
            name: self.name.expect(READ),
            params: self.params,
            result: Box::new(self.result.expect(READ)),
            refuses: self.refuses,
            measure: self.measure,
            context: self.context,
            description: self.description,
            cases: self.cases,
        })
    }
}

impl Made for CaseLineParts {
    type Object = CaseDecl;
    #[inline]
    fn made(self, r: &mut Reader, _: Pos) -> Result<CaseDecl, Error> {
        Ok(CaseDecl {
            kind: self.kind_test,
            condition: self.condition,
            result: self.result,
            pos: r.dash,
        })
    }
}

impl Made for StateMachineDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        Ok(Decl::StateMachine {
            name: self.name.expect(READ),
            context: self.class_name.expect(READ),
            states: self
                .states
                .into_iter()
                .chain(self.groups.into_iter().flatten())
                .collect(),
            actions: self.actions,
            transitions: self.transitions,
            description: self.description,
        })
    }
}

impl Made for StateLineParts {
    type Object = StateDecl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<StateDecl, Error> {
        Ok(StateDecl {
            name: self.name.expect(READ),
            initial: self.initial,
            is_final: self.r#final,
            description: self.description,
            synonyms: self.other_names,
            container: None,
        })
    }
}

/// `inside Running: …`: states, each with the state it is inside of.
impl Made for StateGroupParts {
    type Object = Vec<StateDecl>;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Vec<StateDecl>, Error> {
        let container = self.container.expect(READ);
        let inside = |mut s: StateDecl| {
            s.container = Some(container.clone());
            s
        };
        Ok(self.states.into_iter().map(inside).collect())
    }
}

impl Made for ActionLineParts {
    type Object = ActionDecl;
    #[inline]
    fn made(self, r: &mut Reader, _: Pos) -> Result<ActionDecl, Error> {
        let (effects, updates, calls) = by_kind(self.effects);
        Ok(ActionDecl {
            leaving: self.leaving,
            state: self.state.expect(READ),
            effects,
            updates,
            calls,
            pos: r.dash,
            description: self.description,
        })
    }
}

type Effects = (Vec<(Name, Expr)>, Vec<(Name, Option<Expr>)>, Vec<CallDecl>);

/// Assignments, changes of lists and calls, each in the order written.
#[inline]
fn by_kind(all: Vec<EffectDecl>) -> Effects {
    let (mut effects, mut updates, mut calls) = (Vec::new(), Vec::new(), Vec::new());
    for e in all {
        match e {
            EffectDecl::Set(target, value) => effects.push((target, value)),
            EffectDecl::Update(list, value) => updates.push((list, value)),
            EffectDecl::Call(call) => calls.push(call),
        }
    }
    (effects, updates, calls)
}

/// The event of a timed transition is `time passes`, that of one `when
/// finished` is `finished`.
impl Made for TransitionLineParts {
    type Object = TransitionDecl;
    #[inline]
    fn made(self, r: &mut Reader, _: Pos) -> Result<TransitionDecl, Error> {
        let (event, after) = match (self.event, self.after) {
            (Some(event), _) => (event, None),
            (None, Some((ms, pos))) => (time_passes(pos), Some(ms)),
            (None, None) => (finished(r.dash), None),
        };
        let (effects, updates, calls) = by_kind(self.effects);
        let source = self.source.expect(READ);
        Ok(TransitionDecl {
            event,
            after,
            completion: self.completion,
            params: self.params,
            stays: self.stays,
            target: self.target.unwrap_or_else(|| source.clone()),
            source,
            guard: self.guard,
            effects,
            updates,
            calls,
            afterwards: self.afterwards,
            pos: r.dash,
            description: self.description,
        })
    }
}

/// What a transition does.
pub(crate) enum EffectDecl {
    Set(Name, Expr),
    /// `add VALUE to the LIST`, or `clear the LIST`.
    Update(Name, Option<Expr>),
    Call(CallDecl),
}

impl Made for EffectParts {
    type Object = EffectDecl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<EffectDecl, Error> {
        Ok(match self.kind.expect(READ) {
            EffectKind::SetEffect => {
                EffectDecl::Set(self.target.expect(READ), self.value.expect(READ))
            }
            EffectKind::UpdateEffect => EffectDecl::Update(self.list.expect(READ), self.value),
            EffectKind::CallEffect => {
                let (operation, args, refuse) = self.call.expect(READ);
                EffectDecl::Call(CallDecl {
                    target: self.target.expect(READ),
                    operation,
                    args,
                    refuse,
                })
            }
        })
    }
}

/// The names of an association's ends are read through one another: when
/// one was not read, no name of the association is known, and the error
/// that skipped it is the cause of any that does not resolve.
impl Made for AssociationDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, r: &mut Reader, at: Pos) -> Result<Decl, Error> {
        let to = match r.peek() {
            Tok::Eof => u32::MAX,
            _ => r.pos().line,
        };
        for e in r.errors.iter_mut().rev().take_while(|e| e.pos > at) {
            e.more.get_or_insert_default().skipped = Some((at.line, to));
        }
        Ok(Decl::Association {
            name: self.name.expect(READ),
            ends: self.ends,
            readings: self.readings,
            description: self.description,
        })
    }
}

impl Made for EndLineParts {
    type Object = EndDecl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<EndDecl, Error> {
        let (mult, participant) = self.participant_type.expect(READ);
        Ok(EndDecl {
            name: self.name.expect(READ),
            mult,
            participant,
            description: self.description,
            synonyms: self.other_names,
        })
    }
}

impl Made for ReadingLineParts {
    type Object = ReadingDecl;
    #[inline]
    fn made(self, _: &mut Reader, pos: Pos) -> Result<ReadingDecl, Error> {
        Ok(ReadingDecl {
            words: self.reading_words.expect(READ),
            pos,
        })
    }
}

impl Made for QueryDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        Ok(Decl::Query(Box::new(QueryDecl {
            name: self.name.expect(READ),
            context: self.context,
            params: self.params,
            projection: self.projection,
            distinct: self.unique,
            selects: self.selects,
            follows: self.follows,
            element: self.element,
            list: self.list,
            condition: self.condition,
            ordering: self.order_key.map(|k| (k, self.descending)),
            page: self.page,
            joined: self.joined,
            through: self.order_end,
            description: self.description,
        })))
    }
}

impl Made for RequirementDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        let (name, name_pos) = self.name.expect(READ);
        Ok(Decl::Requirement(Box::new(RequirementDecl {
            name,
            name_pos,
            context: self.context,
            refines: self.refines,
            items: self.items,
            description: self.description,
        })))
    }
}

impl Made for ScenarioDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        let (name, name_pos) = self.name.expect(READ);
        Ok(Decl::Scenario(Box::new(ScenarioDecl {
            name,
            name_pos,
            context: self.class_name.expect(READ),
            checking: self.checking,
            given: self.given,
            steps: self.steps,
            description: self.description,
        })))
    }
}

/// A value given to an attribute, or to a parameter of an event.
impl Made for GivenTextParts {
    type Object = (Name, Expr);
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<(Name, Expr), Error> {
        Ok((self.name.expect(READ), self.value.expect(READ)))
    }
}

impl Made for ExamplesDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        let of = match self.operation {
            Some(name) => ExamplesOf::Operation(name),
            None => ExamplesOf::Format(self.format.expect(READ)),
        };
        Ok(Decl::Examples(Box::new(ExamplesDecl {
            of,
            checking: self.checking,
            examples: self.examples,
            description: self.description,
        })))
    }
}

impl Made for ExampleLineParts {
    type Object = ExampleDecl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<ExampleDecl, Error> {
        Ok(ExampleDecl {
            text: self.text,
            args: self.args,
            gives: self.answer,
            refused: self.refused,
            description: self.description,
        })
    }
}

impl Made for ExampleValueTextParts {
    type Object = (Name, Vec<Expr>);
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<(Name, Vec<Expr>), Error> {
        Ok((self.name.expect(READ), self.example_values.expect(READ)))
    }
}

impl Made for StepLineParts {
    type Object = StepDecl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<StepDecl, Error> {
        let (event, after) = match (self.event, self.after) {
            (None, Some((ms, pos))) => (time_passes(pos), Some(ms)),
            (event, _) => (event.expect(READ), None),
        };
        Ok(StepDecl {
            event,
            after,
            args: self.args,
            refused: self.refused,
            state: self.state,
            holds: self.holds,
            description: self.description,
        })
    }
}

impl Made for PreferenceDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        let (name, name_pos) = self.name.expect(READ);
        Ok(Decl::Preference(Box::new(PreferenceDecl {
            name,
            name_pos,
            context: self.class_name.expect(READ),
            condition: self.condition.expect(READ),
            weight: self.weight,
            applies: self.applies,
            conflicts: self.conflicts,
            source: self.source.map(|s| s.0),
            fix: self
                .fixes
                .into_iter()
                .filter_map(|e| match e {
                    EffectDecl::Set(target, value) => Some((target, value)),
                    _ => None,
                })
                .collect(),
            description: self.description,
        })))
    }
}

impl Made for InstanceDeclarationParts {
    type Object = Decl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<Decl, Error> {
        Ok(Decl::Instance(Box::new(InstanceDecl {
            class: self.class_name.expect(READ),
            name: self.name.expect(READ),
            slots: self.slots,
            description: self.description,
        })))
    }
}

impl Made for SlotLineParts {
    type Object = SlotDecl;
    #[inline]
    fn made(self, _: &mut Reader, _: Pos) -> Result<SlotDecl, Error> {
        Ok(SlotDecl {
            name: self.feature.expect(READ),
            values: self.slot_values.expect(READ),
        })
    }
}
