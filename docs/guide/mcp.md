# MCP servers

The `mcp` profile turns the operations of a model into the tools of a
[Model Context Protocol](https://modelcontextprotocol.io/) server, written in
Python with the official `mcp` SDK. A team that already has a library of
functions states each one's contract in the model; qed generates the server
that offers them to an assistant, with the ranges, units and descriptions of
the parameters in each tool's input schema, and calls the library within the
contract. A hand-written server can be replaced tool by tool.

```sh
qed check model/fixtures/calculator.tuml
qed gen mcp --model model/fixtures/calculator.tuml
# writes generated/mcp/calculator/python-mcp/
#   calculator_mcp/server.py     the server: one function per tool
#   calculator_mcp/tools.py      the contract of each tool, as data
#   calculator_mcp/contract.py   the checks and the call within the contract
#   pyproject.toml               a package needing mcp and pydantic
```

## A tool is an operation of a library

A tool comes from a [bridge](language.md#bridges-operations-of-libraries):
an operation known by its contract and implemented outside the model.

```tuml
Model Tanks, version 1.

Operation filling time with volume (measure in litres from 1 to 100000) and flow (measure in litres per hour from 1 to 5000) gives measure in minutes from 0 to 6000000 or refuses.
> How long a tank of the given volume takes to fill at the given flow; it
> refuses when the flow is too small to fill the tank within a year.

Operation tank area with width (measure in metres with 2 decimals from 0.1 to 100) and depth (measure in metres with 2 decimals from 0.1 to 100) gives measure in square metres with 2 decimals from 0 to 10000.
> The floor area of a rectangular tank.
```

| In the model | In the tool |
| --- | --- |
| the operation's name | the tool's name in snake case (`filling_time`), a title (`Filling time`) |
| its `>` lines | the tool's description (required: a tool without one is refused) |
| a parameter's range | `minimum` and `maximum` of the input schema |
| a measure's unit | the end of the parameter's description (`in litres`) and `x-unit` |
| a measure with decimals | a number in its unit (`0.1` to `100`), with at most that many decimals |
| a text's length, a list's size | `maxLength`, `maxItems` |
| an enumeration | the names of its values (`enum`), its description |
| `or refuses` | the library may give `None`: the client gets an input error |

Every parameter gets a one-line description built from its contract:
`Width: from 0.1 to 100, with at most 2 decimals, in metres.` A number with
no range (a plain `decimal`) is refused: write it as a measure with
decimals. Identifiers and objects are not served yet.

Library operations with a body and operations of a class are not tools:
they are behaviour of the model, which other targets generate.

## The call, within the contract

Each tool calls the function of the same name in the Python module the
profile names, with the parameters as keywords. Generated code checks the
contract on both sides, because a library is not proved:

- arguments outside a range, too long, or with more decimals than the
  resolution are refused before the call, as an input error (`ValueError`,
  which the SDK gives the client as a tool error it can act on);
- a library function returns `None` to refuse; that is an input error for
  an operation that `or refuses`, and a broken contract otherwise;
- a result outside the contract raises `ContractBroken`: an error of the
  library, never passed on as a result.

## The profile

What the model does not say comes from `profiles/mcp.toml`:

```toml
name = "mcp"
cartridges = ["python-mcp"]

[mcp]
library = "calculator_library"   # the module implementing the operations
wrapper = "calculator_wrapper"   # optional: called around every tool
server = "Calculator"            # optional: the server's name (the model's)

[[mcp.options]]                  # a parameter every tool takes, for the wrapper
name = "detail"
description = "How much the answer says: brief or full."
values = ["brief", "full"]
default = "brief"

[mcp.tools.filling_time]
function = "time_to_fill"        # the library's name, when it differs
arguments = { flow = "flow_rate" }
effect = "read-only"             # or writer, or destructive
open_world = false               # true: it calls a service outside
```

`effect` sets the MCP annotations: read-only tools are read-only and
idempotent; a writer adds or changes things without removing what it did not
write; a destructive tool may overwrite or remove. A key that names no tool
of the model, or no parameter of the tool, is refused.

## The wrapper: what a team adds

qed generates nothing specific to one team: its result envelope, its
disclaimers, its limits on arguments, remote dispatch or concurrency limits
belong in a module the team writes once. The server imports the module named
by `wrapper` and calls, for every tool:

```python
def around(tool, arguments, options, call):
    # tool: contract.Tool (name, title, description, effect, open_world,
    #       parameters and result, each a contract.Value with its unit,
    #       range, decimals, length, size and description)
    # arguments: the parameters, by their public names
    # options: the profile's options, by name
    # call(arguments): runs the library within the contract, gives its result
    result = call(arguments)
    return {"tool": tool.name, "result": result}
```

The wrapper may change the arguments, refuse them (raise `ValueError`), run
the call elsewhere, or shape the result. `create_server(names)` builds a
server with a subset of the tools, for tool sets.

## Checks

- `cargo test -p qedra-cartridge-python-mcp` regenerates the server of the
  calculator and compares it with `generated/mcp/calculator/python-mcp/`.
- `scripts/check-mcp.sh` (CI, or any machine with `pip install
  'mcp>=1.10,<2'`) imports the server with a made-up library and wrapper,
  lists its tools, checks that every number has a range and every parameter
  a description, and calls the tools inside and outside their contracts.

## Not yet

- Parameters have no description of their own in the language: the
  description is built from the contract.
- Whether a tool reads or writes, and the Python module of a bridge, are in
  the profile; the language could state them on the operation.
- No path types (files of a workspace): a path is a text with a length.
- Units are those of the model: a client cannot send a value in another
  unit of the same dimension yet.
- A tool gives one value: a record (an object of a class) as the result,
  and the output schema it would give, are not generated yet; nor is an
  output schema for what the wrapper returns.
- A text has a maximum length only: no minimum length and no pattern (such
  as an identifier of 64 hexadecimal digits).
- `None` from the library is a refusal; a tool that answers "not found" as
  a normal result must say so in its library's value for now.
- The library is a module of functions: a library object made per request
  (bound to a workspace, for example) is the wrapper's to arrange.
- Errors the SDK finds while validating the input schema are reported by
  the SDK before the wrapper runs.
