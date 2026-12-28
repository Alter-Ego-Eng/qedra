# IFML: what qed covers

OMG's [Interaction Flow Modeling Language](https://www.omg.org/spec/IFML/) (IFML 1.0) describes what
the front end of an application shows, what a person can do there and what follows. qed's
[web applications](../guide/web-applications.md) take its concepts and its names, written as instances
of [`model/self/application.tuml`](../../model/self/application.tuml) rather than drawn. This page says
construct by construct how far that goes (roadmap step 51f). The words here are ours; the specification
is OMG's, free to read at the link. The table was written from knowledge of IFML and has not been compared with the
specification line by line yet (OMG's site refuses automated readers, so that needs a person with the
document): tell us where it is wrong.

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
| Window, modal and modeless | planned | |
| Menu | partly | the `flows` of a screen are its navigation; no menu has its own components |
| View component | covered | `ViewComponent`, one of the kinds below |
| List | covered | `ResultList` (what an operation answers), `ElementTable` and `OutlineList` (elements of the document, by the groups of an `ElementGrouping`), `HistoryList` (its versions) |
| Details | covered | `DetailsView`: the values of what is selected; `VersionView`: those of the version itself |
| Form, field, selection field | covered | `CommandForm`: its fields are the values of the command's class, with their ranges, lengths, choices and units; `SignInForm`, `WordsForm` |
| Filter, search field | partly | `ElementSearch`: words typed leave out the elements that lack one, in every list and drawing of the screen; a filter by a value of its own (a range, a choice) and a search in what an operation answers are planned |
| Slot, prefilled field | partly | a field starts with the initial value of the model; prefilling it from the element selected is planned |
| View component part | partly | the columns of a list, the fields of a form; each a value of a class, not an element of its own |
| Data binding, visualization attributes | covered | the operation a list `loads`, its `list` and its `columns` |
| Conditional expression, ordering of a binding | outside, by design | which rows and in which order is the service's answer: rules and computation stay there |

## Events, actions and flows

| IFML | | In qed |
| --- | --- | --- |
| Select event | covered | choosing a row (`opens`); selecting elements, in any component |
| Submit event | covered | sending a form |
| Event of a container or component | covered | a `NavigationFlow` (`event`), the events of an outside component |
| System event | partly | somebody else's newer version, asked for now and then (`watches`); a session that ends |
| Time event | partly | what is still being made is asked for again until it is there (`VersionNote`) |
| Landing event | covered | the address of the page says the screen and the document; it is followed only where the flow leads |
| Jump event | planned | with landmarks |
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
| Context, device and position | partly | one layout for wide and narrow windows, by construction; the model says only which components get the room (`middle`) and which start folded |
| Module, port | planned | a component used in several screens is written once for each today |
| Domain model, domain concept | covered | the classes of the model the application uses |
| Behaviour concept, dynamic behaviour | covered | the operations of the service |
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
