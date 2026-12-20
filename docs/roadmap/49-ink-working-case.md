# A design project as a working case (step 49)

Asked on 2026-12-18. ink, a sibling project for building design, builds
on qed: it uses qed's controlled language, a UML model as its scene model,
qed's generation of files, and qed's rules, hints and fixes. qed provides the
foundations; the design knowledge and the drawing stay in ink. qed's own
working case is a small house model (`model/domain/house.tuml`): rooms,
their uses and areas, openings and orientations; `model/domain/home.tuml`
writes one house.

## Order of work

1. **A stable interface for a pinned binary.** `parse`, `check` and `apply`
   print one JSON object per run, with a version (`qed.v1`), documented in
   [the JSON contract](../reference/json-contract.md). A program pins both
   `qed` and the gate `qed-check` to one commit; downloadable release
   binaries only with the maintainer's approval.
2. **Instances (step 38a).** Objects written in the controlled language
   (`The House Courtyard has:`, one value per line), checked by the gate
   (types, ranges, multiplicities, enumerations, references, rules), in
   canonical JSON shared by Rust and Lean, and changed by patches.
3. **Command cartridges.** A profile names an external program. qed sends it
   the IR, the instances and the profile settings as one JSON object on
   standard input, and receives the files and refusals as JSON. qed writes
   the files, runs the program twice and compares the bytes, and keeps
   `--check`. The program must be pinned.
4. **Measures for buildings (step 48, part 3, brought forward).** Length,
   area, angle and orientation, with dimensions checked by the gate and
   conversions by exact factors. Tolerances follow with step 48's
   uncertainty work.
5. **Preferences.** Weighted, sourced conditions, apart from `Rule`, so
   rules stay invariants the gate proves and services enforce. A preference
   has a weight, a condition, an applicability condition, conflicts with
   other preferences, a mandatory source, and an optional fix as a patch
   template over instances. The gate checks a catalogue is well formed and
   evaluates each preference on instances; `qed check --format json` lists
   per instance and preference its name, weight, result (holds, does not
   hold, not applicable) and the elements involved. Scoring and search
   stay in the program that uses them. Catalogues are packs other models
   use (step 32).
6. **Declared verbs (step 37)**, after preferences.

Declined: geometric value types in the platform-independent model. The
model holds the program and the topology, with dimensions as measures;
shapes are computed by the program that draws them.

## Progress

- 2026-12-18: 1 done, the JSON contract `qed.v1`. 2 done, instances (step
  38a, [Instances](../guide/instances.md)). 3 done, command cartridges
  ([Command cartridges](../guide/commands.md)): text and bytes, refusals,
  an optional timeout, a second run compared byte for byte. 4 started:
  measures in whole numbers of a unit ([Measures](../guide/measures.md)),
  with the unit catalogue as a model and the gate's unit checks; the house
  model states its areas and lengths as measures.
- 2026-12-18: 5 done, preferences ([Preferences](../guide/preferences.md)):
  `Preference "NAME" for a CLASS:` with a weight, when it applies,
  conflicts, a source and a fix; catalogues are models that use the
  model of their classes (`model/domain/patterns.tuml`); the gate checks
  them (P.*), evaluates them on instances (`qed-check --evaluate`), and
  `qed check --format json` lists the results with each fix as a patch of
  the model that writes the instance.
- 2026-12-18: 4 continued, measures with decimals (`measure in metres with
  2 decimals`): values as written in the model, whole numbers of the
  resolution for the gate and the generators. Conversions between units,
  then decimals on parameters, when a user needs them.
- 2026-12-18: 4 continued, decimals on the parameters of events and
  operations, and exact conversions (`the width in millimetres`): the
  factor is a whole number computed by the resolver and checked by the
  gate (U.Convert); coarser conversions are refused, so no rounding is
  ever implied ([Measures](../guide/measures.md#conversions)).
- 2026-12-18: 6 started, associations read as verbs (step 37d): a reading
  per association (`- the house stands on the parcel`), relative clauses
  in both directions and in quantifiers, with `there is no` for negation
  ([Language](../guide/language.md#associations-read-as-verbs)).
- 2026-12-20: 4 continued, numbers written with their units (`the floor
  is at least the pupils times 1.8 square metres`): a conversion of the
  number by one, of that unit for the gate, placed at the resolution of
  the measure it is compared with, inside a product too
  ([Measures](../guide/measures.md#numbers-with-units)); and `qed ir lower`,
  the model as the gate reads it, so ink reads the lowered values instead
  of mirroring the lowering.
