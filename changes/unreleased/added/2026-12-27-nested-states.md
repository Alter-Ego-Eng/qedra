- **States inside other states, and entry and exit actions** (roadmap step 42a, first part,
  [guide](docs/guide/language.md#states-inside-other-states),
  [exact meaning](docs/reference/state-machines.md)): `inside Running: Priming (initial), Delivering`,
  `entering Running, set …`, `leaving Running, set …`; transitions that do not leave their source
  (`Running stays`, `Running stays and moves to Priming`) and that follow when it is finished (`when
  finished, Running becomes Idle`). The meaning is OMG's (PSSM): the innermost transition first, states
  left from the inside out and entered from the outside in. Every target gets it, as one flat machine
  made before the gate; the gate judges both machines (five new rules, `SM.Nested` to `SM.Entered`) and
  proves that they do the same. 15 of the 16 cases of OMG's test suite that qed can write run as
  published, of 104 ([score](docs/benchmarks/results/pssm.md)).
