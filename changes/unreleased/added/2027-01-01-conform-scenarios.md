- **`qed conform` runs the scenarios of a model** on the generated C and `no_std` Rust, and on code of your own
  bound to a model: each is reported by its name and the requirements it checks, with the first step where the
  code differs. One that the code cannot run is reported as such. Tests of generated Rust now also pass values
  of enumerations to events (step 65h).
