- `qed gen web` writes an interactive [web application](docs/guide/web-applications.md) (roadmap step 51): screens
  over a versioned document that people change by a closed set of typed commands. The application is a
  model of instances of `Application`, which qed brings, with [IFML's names](docs/reference/ifml.md); the flow between
  its screens is a state machine the gate checks. Tables, outlines, details, a form for each command with
  its ranges and units, commands in words, history and undo share one selection; a newer version of
  somebody else is noticed and never overwritten; refusals are shown at their field. A view component of the
  team's own (a plan, a map, a scene) is declared by three classes and checked while it runs. Static files in strict
  TypeScript with React, a strict content security policy, light and dark, usable with the keyboard.
- `qed lift --openapi FILE --operations NAME...` lifts named operations of a service described by OpenAPI
  3.1, and types of a JSON Schema, into a model that such an application uses; what a model cannot say is refused or
  listed with its place.
