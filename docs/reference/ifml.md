# IFML: what qed covers

OMG's [Interaction Flow Modeling Language](https://www.omg.org/spec/IFML/) (IFML 1.0) describes what
the front end of an application shows, what a person can do there and what follows. qed's
[web applications](../guide/web-applications.md) take its concepts and its names, written as instances
of [`model/self/application.tuml`](../../model/self/application.tuml) rather than drawn. This page says
construct by construct how far that goes (roadmap step 51f). The words here are ours; the specification
is OMG's, free to read at the link. The table was compared with the metamodel chapter of the specification (sections 8.2 to 8.4:
data types, Core and Extensions) on 2026-12-28; the diagram interchange, the profile and the mappings
(chapters 10 and 11) are not covered. Tell us where it is wrong.

Each row says one of:

- **covered**: qed says the same thing, and with what;
- **partly**: qed says part of it, and the row says which part;
- **planned**: not yet;
- **outside, by design**: left out on purpose, with the reason.

## Containers and components

| IFML | | In qed |
| --- | --- | --- |
| View container | covered | `ViewContainer`: a screen, with its title and its components |
| Default container | covered | the screen of the flow's initial state |
| Exclusive containers (XOR) | covered | the screens of an application: one state of the flow at a time |
| Landmark container | planned | today each screen lists the ways out it offers (`flows`) |
| Containers in containers | planned | they come with composite states (step 42a); a screen has components only |
| Window (`isNewWindow`, `isModal`) | planned | |
| Menu (a container with neither components nor containers inside) | partly | the `flows` of a screen are its navigation; a menu of its own, with entries that are events, is not written |
| View component | covered | `ViewComponent`, one of the kinds below |
| List | covered | `ResultList` (what an operation answers), `ElementTable` and `OutlineList` (elements of the document, by the groups of an `ElementGrouping`), `HistoryList` (its versions) |
| Details | covered | `DetailsView`: the values of what is selected; `VersionView`: those of the version itself; `AnswerView`: values and tables of what an operation answers about the version |
| Form, simple field, selection field (`isMultiSelection`), slot, validation rule | covered | `CommandForm`: its fields are the values of the command's class, with their ranges, lengths, choices and units; `SignInForm`, `WordsForm` |
| Filter, search field (not a class of IFML 1.0: a form and a list with a condition) | partly | `ElementSearch`: words typed leave out the elements that lack one, in every list and drawing of the screen; a filter by a value of its own (a range, a choice) and a search in what an operation answers are planned |
| Slot, prefilled field | partly | a field starts with the initial value of the model; prefilling it from the element selected is planned |
| View component part | partly | the columns of a list, the fields of a form; each a value of a class, not an element of its own |
| Data binding, visualization attributes | covered | the operation a list `loads`, its `list` and its `columns` |
| Conditional expression of a binding (`DataBinding`), content binding by address | outside, by design | which rows and in which order is the service's answer: rules and computation stay there. IFML has no ordering construct of its own |

## Events, actions and flows

| IFML | | In qed |
| --- | --- | --- |
| Select event (`OnSelectEvent`) | covered | choosing a row (`opens`); selecting elements, in any component |
| Submit event (`OnSubmitEvent`) | covered | sending a form |
| Event of a container or component | covered | a `NavigationFlow` (`event`), the events of an outside component |
| System event (`actionCompletion`, `specialCondition`, `time`) | partly | `actionCompletion` is the action events below; `specialCondition`: a session that ends, a service that fails; `time`: what is still being made is asked for again until it is there (`VersionNote`), and somebody else's newer version is asked for now and then (`watches`) |
| Load event (`OnLoadEvent`: a view element is computed and drawn) | partly | what a list `loads` is asked for when its screen is shown; no flow leaves from the load |
| Landing event | covered | the address of the page says the screen and the document; it is followed only where the flow leads |
| Jump event (a throwing event that redirects to a landing event) | planned | with landmarks |
| Navigation flow | covered | a transition of the flow's state machine, and what offers it |
| Data flow | partly | one selection shared by all the components of a screen, and the version of the document; no other flow between two components |
| Action | covered | a `ServiceOperation`: the service does it, never the page |
| Action event (what an action ends in) | covered | done, refused with a reason at its field, outdated, signed out, failed: the same five for every operation |
| Parameter, parameter binding | covered | the document, its version, the selection and the reason, bound by the names of the `VersionedDocument`; the inputs of an outside component (`shows`, `selection`, `hidden`) |
| Interaction flow expression | outside, by design | which flow is followed is a transition of the state machine, not an expression beside it |

## Conditions, contexts and the rest

| IFML | | In qed |
| --- | --- | --- |
| Activation expression | partly | `seen by`: which actors see a component; `telling` and `fits`: for which selected elements a command is there; `locked`: a version nobody can change. No free expression |
| Context, user role | covered | the actors of the model and what the session says somebody is, everywhere or team by team |
| Context dimension: device | partly | one layout for wide and narrow windows, by construction; the model says only which components get the room (`middle`) and which start folded |
| Context dimension: position (location, orientation) | planned | |
| Context variable (`SimpleContextVariable`, `DataContextVariable`, with a scope) and the event that sets one | partly | the session, the selection and the sheet's own state (search words, hidden groups) are the variables a screen has; none is declared by name in the model, and none throws an event |
| Viewpoint (the elements of one role, device or position) | partly | `seen by` says it component by component; no set of elements has a name of its own |
| Module, port | planned | a component used in several screens is written once for each today |
| Domain model, domain concept | covered | the classes of the model the application uses |
| Behaviour concept, dynamic behaviour (UML behaviours, BPMN activities) | partly | the operations of the service; a BPMN activity is not read |
| Constraint | covered | the rules and the ranges of those classes |
| Annotation | covered | a description (`>`) on any element |
| The diagram | planned | as a projection in the [review](../guide/review.md); the flow is drawn today as any state machine |
| Exchange in XMI | planned | when a tool that reads it is in use |

## What qed adds

- **A flow is a state machine the gate checks**: every screen can be reached, none is a dead end by
  mistake, no event has two outcomes ([language](../guide/language.md#state-machines)).
- **A versioned document changed by a closed set of typed commands**: opening it, the version a command
  was made for, its reason, what it touched, its history and undo, somebody else's version noticed and
  never overwritten.
- **Components from outside**, each with a contract of three classes (inputs, events, commands) from
  which its types are generated and by which it is checked while it runs.
- **Rights in the model**: the actors of the screens are those of the rest of the model.
