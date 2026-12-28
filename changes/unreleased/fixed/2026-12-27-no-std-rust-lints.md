- `no_std` Rust: a sum over a list of 32-bit integers no longer converts each to `i32`, two negations
  are written as none, and of two cases that begin with a negated interval or truth the other comes
  first: clippy's pedantic lints, which the crate promises to pass, refused them. A choice inside a
  longer one, and a sum inside a sum that needs the object, are given the function's own arguments
  instead of `self`, which did not compile; so are the methods a list needs when only a query's
  condition has a quantifier.
