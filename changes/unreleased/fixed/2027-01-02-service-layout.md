- **Every file of a Rust service is laid out as rustfmt does.** Long lines, a `use` of one name or none, a router
  without protected operations and closures in nested calls were not, and the tests that should have said so could
  not fail. Regenerating changes the layout of some files, not what they do.
