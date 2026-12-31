# Research and references

Our own notes and the bibliography behind qed's design. **No downloaded papers
are committed** (copyright and repository size): keep local copies under any
`downloads/` folder, which git ignores, and link to open-access versions instead.

- [LLMs, grammars and model-driven generation](llm-model-driven-generation.md):
  annotated bibliography (about 80 open-access papers, 2020–2026) and design
  implications for qed.
- Topic notes:
  - [grammar-constrained decoding](notes/grammar_constrained_decoding.md)
  - [LLMs in model-driven engineering and controlled natural languages](notes/llm_mde_and_cnl.md)
  - [verifier feedback loops](notes/verifier_feedback_loops.md)
  - [model plus generator versus direct code](notes/model_plus_generator_vs_direct.md)
  - [other engineering domains](notes/multi_domain_engineering.md)
  - [executable UML, Alf/fUML and the standards](notes/executable_uml_and_standards.md)
  - [model differencing and its visualisation](notes/model_diff_visualisation.md)
  - [change impact and risk presentation for review](notes/impact_and_risk.md)
  - [making LLM–tool interaction cheap](notes/llm_tool_efficiency.md)
  - [deterministic repair before and alongside LLMs](notes/deterministic_repair.md)
  - [benchmarks against agentic and spec-driven frameworks](notes/benchmarks_sota_frameworks.md)
  - [lexical data for synonyms and hints: sources and licences](notes/lexical_data.md) (2026-12-18)
  - reverse engineering and round trip (2026-12-08):
    [static model recovery](notes/reverse_engineering/static_model_recovery.md),
    [LLM code-to-model](notes/reverse_engineering/llm_code_to_model.md),
    [automata learning and conformance](notes/reverse_engineering/automata_learning_conformance.md),
    [round-trip synchronisation](notes/reverse_engineering/round_trip_synchronization.md)
- [Lift code into models, then prove it](reverse-engineering.md): reverse
  engineering a model from existing projects and lifting direct code edits
  back into patches; annotated bibliography, a design for qed, open research
  gaps (2026-12-08).
- [Trusted translation between languages](translation.md): code lifted into a
  model, gated, generated in another language, with conformance on both
  sides; language models, assumptions, and where translation choices
  (splits, idioms, emulations) are recorded (2026-12-11).
- [Model transformations and validation](transformations.md): every step
  between metamodels a validated transformation, a procedure metamodel
  shared by the fixed-size cartridges, rewrites for idioms and emulations,
  printers that only print (2026-12-11).
- [Text formats](text-formats.md): what a text may contain, as a readable
  regular pattern declared once by name; lengths and list sizes on both
  sides; one regular-expression subset for Python, Rust, PostgreSQL and JSON
  Schema (2026-12-24).
- [The field at the end of 2026](field-2026.md): what the measurements of spec-driven development, the benchmarks of
  verified code written by LLMs and the recent positions on models ask of qed; how far each source was read is
  said (2027-01-01).
- [Merging models](merging-models.md): three-way merging by element, its laws, the
  smallest failing set of changes, and Git's merge drivers (step 61).
- [Times](date-time.md): `moment` (an instant in UTC) and `date` (a day of
  the calendar) against UML, fUML, Alf, OCL and SysML v2's ISO 8601; `is
  before` and `is after`; one representation on every target (2026-12-24).

## Standards and languages

| Name | Use in qed |
| --- | --- |
| [NRL, Natural Rule Language](https://nrl.sourceforge.net/) | Vocabulary of the rule language |
| [OMG Alf 1.1](https://www.omg.org/spec/ALF/1.1/) and [fUML 1.5](https://www.omg.org/spec/FUML/1.5/) | Semantic reference: qed cartridges are *translational execution* (Alf §2.3); S2 targets a subset of Alf Minimum Conformance |
| OMG UML 2.5.1, MARTE 1.3, SysML 2.0 | State-machine constraints behind the gate rules; profiles as the domain extension mechanism; SysML v2 textual target |
| [Lean 4](https://lean-lang.org/) | Verification gate and proofs |
| [JSON Schema 2020-12](https://json-schema.org/) | Published IR schema |
