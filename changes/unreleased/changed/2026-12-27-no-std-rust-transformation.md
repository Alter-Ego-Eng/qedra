- The `rust-no-std` cartridge is a transformation and a printing grammar (steps 54d and 56c):
  `model/transformations/rust-no-std.tuml` makes the crate's source, with Rust's expressions,
  statements and items as a metamodel, and `model/grammar/rust.print.ebnf` lays it out as rustfmt
  does. The output is the same, byte for byte, on every model of the repository, of the documentation and of the
  tests; the Rust that wrote it (2,958 lines, now 265) is retired for a record of what it wrote.
