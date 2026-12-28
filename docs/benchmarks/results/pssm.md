# OMG's state machine tests

The test suite of OMG's [Precise Semantics of UML State Machines](https://www.omg.org/spec/PSSM/)
(PSSM), case by case, under the published names. A case counts as written when each UML
construct it uses has one in qed; the models are our own (`model/pssm/`), and none of OMG's
files is copied. Each written case is sent the events of the suite, and what runs, in
order, is compared with the trace the suite expects: on the simulator, on the generated
C and on the generated `no_std` Rust. An event that no transition names is not sent.
The cases and their traces were read in the copy of the suite that
[Eclipse Papyrus Moka](https://eclipse.googlesource.com/papyrus/org.eclipse.papyrus-moka/)
publishes with its sources, as omg.org refuses automated downloads: OMG's last revision
may count otherwise. Written by `crates/sim/tests/pssm.rs`.

| Cases | Written in qed | Run as published | Run otherwise | Not written |
| ---: | ---: | ---: | ---: | ---: |
| 104 | 15 | 14 | 1 | 89 |

Read as: qed says little of the suite yet, and means the same where it does, but for one
case. In every case the suite's machine ends by sending a signal to its tester, which qed
has not either; the traces do not show it.

## Written

| Case | Model | |
| --- | --- | --- |
| Behavior 001 | [`behavior-001.tuml`](../../../model/pssm/behavior-001.tuml) | as published |
| Behavior 002 | [`behavior-002.tuml`](../../../model/pssm/behavior-002.tuml) | as published |
| Transition 001 | [`transition-001.tuml`](../../../model/pssm/transition-001.tuml) | as published |
| Transition 007 | [`transition-007.tuml`](../../../model/pssm/transition-007.tuml) | as published |
| Transition 010 | [`transition-010.tuml`](../../../model/pssm/transition-010.tuml) | as published |
| Transition 011-A | [`transition-011a.tuml`](../../../model/pssm/transition-011a.tuml) | as published |
| Transition 011-C | [`transition-011c.tuml`](../../../model/pssm/transition-011c.tuml) | **otherwise**: the state around the source is left and entered again, as its name says; PSSM neither leaves nor enters it, and it is finished |
| Transition 016 | [`transition-016.tuml`](../../../model/pssm/transition-016.tuml) | as published |
| Transition 020 | [`transition-020.tuml`](../../../model/pssm/transition-020.tuml) | as published |
| Event 001 | [`event-001.tuml`](../../../model/pssm/event-001.tuml) | as published |
| Event 002 | [`event-002.tuml`](../../../model/pssm/event-002.tuml) | as published |
| Event 008 | [`event-008.tuml`](../../../model/pssm/event-008.tuml) | as published |
| Event 016-A | [`event-016a.tuml`](../../../model/pssm/event-016a.tuml) | as published |
| Event 018 | [`event-018.tuml`](../../../model/pssm/event-018.tuml) | as published |
| Entering 005 | [`entering-005.tuml`](../../../model/pssm/entering-005.tuml) | as published |

## Not written, by what is missing

| Missing in qed | Cases that need it | of which need nothing else |
| --- | ---: | ---: |
| regions side by side | 31 | 8 |
| do activities | 14 | 6 |
| entry points | 12 | 4 |
| deferred events | 10 | 4 |
| exit points | 10 | 3 |
| history | 8 | 6 |
| junctions | 7 | 3 |
| operations as events | 7 | 4 |
| event data in entry, exit and later effects | 6 | 0 |
| machines that refine another | 6 | 4 |
| choices | 4 | 2 |
| fork | 4 | 0 |
| join | 4 | 0 |
| a free choice between transitions | 3 | 2 |
| machines of no class | 3 | 3 |
| terminate | 3 | 1 |
| unbounded chains of finished states | 2 | 1 |
| inner states without an initial one | 1 | 1 |
| two transitions on one event between the same states | 1 | 1 |

| Case | Missing |
| --- | --- |
| Behavior 003-A | do activities |
| Behavior 003-B | do activities |
| Behavior 003-C | do activities |
| Behavior 004 | do activities |
| Transition 011-B | entry points |
| Transition 011-D | regions side by side, exit points |
| Transition 011-E | entry points, exit points |
| Transition 015 | do activities |
| Transition 017 | regions side by side, do activities |
| Transition 019 | regions side by side, join |
| Transition 022 | unbounded chains of finished states |
| Transition 023 | regions side by side, entry points, exit points, fork, junctions, event data in entry, exit and later effects |
| Event 009 | regions side by side |
| Event 010 | a free choice between transitions |
| Event 015 | a free choice between transitions |
| Event 016-B | regions side by side |
| Event 017-A | two transitions on one event between the same states |
| Event 017-B | do activities, event data in entry, exit and later effects |
| Event 019-A | operations as events |
| Event 019-B | operations as events |
| Event 019-C | operations as events |
| Event 019-D | operations as events |
| Event 019-E | regions side by side, operations as events |
| Event 019-F | do activities, operations as events |
| Entering 004 | inner states without an initial one |
| Entering 009 | entry points |
| Entering 010 | regions side by side |
| Entering 011 | regions side by side |
| Exiting 001 | regions side by side |
| Exiting 002 | do activities |
| Exiting 003 | regions side by side |
| Exiting 004 | exit points |
| Exiting 005 | regions side by side |
| Entry 002-A | regions side by side, entry points |
| Entry 002-B | regions side by side, entry points |
| Entry 002-C | entry points |
| Entry 002-D | entry points |
| Entry 002-E | regions side by side, entry points |
| Entry 002-F | entry points, event data in entry, exit and later effects |
| Exit 001 | exit points |
| Exit 002 | regions side by side, exit points |
| Exit 003 | exit points |
| Choice 001 | choices, unbounded chains of finished states |
| Choice 002 | choices, a free choice between transitions |
| Choice 003 | choices |
| Choice 004 | choices |
| Fork 001 | regions side by side, exit points, fork |
| Fork 002 | regions side by side, fork |
| Join 001 | regions side by side, fork, join |
| Join 002 | regions side by side, join |
| Join 003 | regions side by side, join, event data in entry, exit and later effects |
| Junction 001 | junctions |
| Junction 002 | junctions |
| Junction 003 | junctions |
| Junction 004 | regions side by side, junctions |
| Junction 005 | regions side by side, junctions |
| Junction 006 | entry points, exit points, junctions, event data in entry, exit and later effects |
| Terminate 001 | regions side by side, terminate |
| Terminate 002 | regions side by side, do activities, terminate |
| Terminate 003 | terminate |
| Final 001 | regions side by side |
| Deferred 001 | deferred events |
| Deferred 002 | deferred events |
| Deferred 003 | deferred events |
| Deferred 004-A | regions side by side, deferred events |
| Deferred 004-B | regions side by side, deferred events |
| Deferred 005 | deferred events |
| Deferred 006-A | do activities, deferred events |
| Deferred 006-B | do activities, deferred events |
| Deferred 006-C | regions side by side, do activities |
| Deferred 007 | deferred events, event data in entry, exit and later effects, operations as events |
| History 001-A | history |
| History 001-B | history |
| History 001-C | regions side by side, history |
| History 001-D | history |
| History 002-A | history |
| History 002-B | regions side by side, history |
| History 002-C | history |
| History 002-D | history |
| Redefinition 001 | machines that refine another |
| Redefinition 002 | machines that refine another |
| Redefinition 003 | machines that refine another |
| Redefinition 004 | machines that refine another |
| Redefinition 005 | do activities, machines that refine another |
| Redefinition 006 | deferred events, machines that refine another |
| Standalone 001 | machines of no class |
| Standalone 002 | machines of no class |
| Standalone 003 | machines of no class |
| Other TransitionExecutionAlgorithm | entry points, exit points |
