- Cartridges written in qed and kept outside it ([guide](docs/guide/own-cartridge.md), roadmap step 50): a
  profile names metamodels, transformations, printing grammars, a target model and texts to copy
  (`[outside.NAME]`), and `qed gen`, `qed check --profile-file` and the library run them like a built-in
  cartridge, with nothing compiled. Every part is checked first, and a problem is told at its line in the
  project's own file. `qed cartridge-test` runs one twice and names the parts nothing uses.
  `qed read` reads a data file by the grammar that prints it into instances of its metamodel, and
  `qed edit` changes, copies, adds and removes records with every other byte left as it is, records of
  types nobody described included; it refuses to remove one still referred to, and lists the records a
  change may have made wrong. The library has them as `read_data`, `read_records` and `edit_data`.
  Example: `examples/exchange`, run in CI by `scripts/check-exchange.sh`.
