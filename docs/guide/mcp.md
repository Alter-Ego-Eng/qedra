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
#   calculator_mcp/routing.py    where each tool runs, the tool sets, as data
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
| a decimal with a range ([measures](measures.md#ranges-of-decimals)) | a number within it; an excluded bound (`decimal greater than 0 and at most 1`) is `exclusiveMinimum` or `exclusiveMaximum` (pydantic `gt`, `lt`); a range with one bound (`decimal at least 0`) has that bound alone (pydantic `ge=0`) |
| a text's length, a list's size | `maxLength`, `maxItems` |
| an enumeration | the names of its values (`enum`), its description |
| `moment`, `date` ([times](times.md)) | pydantic `datetime` and `date` (`format: date-time`, `date`); a moment must be in UTC, said in the description (`a moment in UTC, as 2026-12-24T09:30:00Z`) |
| `or refuses` | the library may give `None`: the client gets an input error |
| (profile) `optional_result` | the library's `None` is the result: "not found" |

Every parameter gets a one-line description built from its contract:
`Width: from 0.1 to 100, with at most 2 decimals, in metres.` A number with
no range is refused: give a plain `decimal` a range (`decimal greater than
0 and at most 1`), or write it as a measure with decimals. Identifiers and objects are not served yet.

Library operations with a body and operations of a class are not tools:
they are behaviour of the model, which other targets generate.

### Objects

A parameter or a result may be an object of a class (`with site (Site)`).
Its class is a pydantic model in `models.py`, each field typed and bounded
as a parameter is; an object contained in it (`- settings: Settings`) is a
nested model, and an object of one of several kinds (an abstract class) a
discriminated union: each kind's model has a field `kind` naming it, and the
union is `Annotated[AutoElevation | ListedElevation,
Field(discriminator="kind")]`. The contract (`tools.py`, one `Part` per
class) checks every field again before the library is called and on the
result. A reference inside an object is refused: give the object, or its
identifier.

An object of a class that belongs to one of two owners (`A Load belongs to
a Floor or a Wall.`) has one optional field per owner end, the owner's
identifier (`floor: str | None`), and its model a validator that refuses
anything but exactly one; the contract (`Part.owners`) checks the same.

## The call, within the contract

Each tool calls the function of the same name in the Python module the
profile names, with the parameters as keywords. Generated code checks the
contract on both sides, because a library is not proved:

- arguments outside a range, too long, or with more decimals than the
  resolution are refused before the call, as an input error (`ValueError`,
  which the SDK gives the client as a tool error it can act on);
- a library function returns `None` to refuse; that is an input error for
  an operation that `or refuses`, and a broken contract otherwise, unless
  the result is optional (below);
- a result outside the contract raises `ContractBrokenError`: an error of the
  library, never passed on as a result.

### Personal data

A tool may take and give personal data: `Operation find member with wanted
(email address) …`, or an object with such attributes
([language](language.md#personal-data-and-secrets)). The SDK's own error for a
refused argument repeats the argument, and an error is kept in the conversation
and often in a log. So the server of a model with personal data says which
argument is wrong and why, and never what it was: `find_member refused its
arguments: wanted: String should match pattern …`. An object prints without its
marked values, and the description of the argument says that it is personal
data, so that an agent knows too.

What a tool gives reaches the agent: that is what the tool is for. What the
library writes to a log or puts in an exception is the library's, and the SDK
writes whole messages to its log at the level `DEBUG`: leave that off where
personal data is real. Secrets are refused.

## The profile

What the model does not say comes from `profiles/mcp.toml`:

```toml
name = "mcp"
cartridges = ["python-mcp"]

[mcp]
library = "calculator_library"   # the module implementing the operations
wrapper = "calculator_wrapper"   # optional: called around every tool
server = "Calculator"            # optional: the server's name (the model's)
context = "calculator_context:workspace"  # optional: a factory per tool call
context_keyword = "workspace"    # the library's keyword for it (`context`)
worker_tools = ["mean_load"]     # forwarded by a gateway to a worker
line_length = 100                # optional: 88 (ruff's default)

[mcp.sets]                       # named tool sets
core = ["rectangle_area", "filling_time", "label"]
log = ["record_reading", "last_level", "mean_load"]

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

[mcp.tools.last_level]
optional_result = true           # None is "not found", not a refusal
```

`effect` sets the MCP annotations: read-only tools are read-only and
idempotent; a writer adds or changes things without removing what it did not
write; a destructive tool may overwrite or remove. A key that names no tool
of the model, or no parameter of the tool, is refused; so is a set or
`worker_tools` naming a tool the model does not have (the error lists the
tools), a tool named twice, and an empty set.

### The context of a tool call

A library whose functions read or write the caller's workspace needs it on
every call; in a cloud deployment it is bound per request (a `ContextVar`).
`context = "module:function"` names a factory the server calls once per
tool call, before the wrapper and the library, with the `contract.Tool`:

```python
# calculator_context.py
from contextvars import ContextVar

CURRENT: ContextVar[Workspace] = ContextVar("workspace")

def workspace(tool):
    return CURRENT.get()
```

What the factory gives goes to the library as one more keyword argument,
`context_keyword` (`context` when the profile does not say), after the
tool's parameters: `last_level(tank="T1", workspace=ws)`. The library stays
a module of functions; a library made per request (a class built around the
workspace) is not generated: one keyword keeps the functions testable alone
and lets the wrapper see the same object. A parameter whose library keyword
is the context's is refused. The wrapper receives the context as
`call.context` (below). Without `context`, the library gets its parameters
only, as before.

### Tool sets and routing

`[mcp.sets]` names sets of tools, in the order given. `server_of("core")`
in `server.py` builds the server of one set, `create_server(names)` that of
any list of tools, and `python -m calculator_mcp core` (or the package's
script) serves a set on standard input and output; with no argument, every
tool.

`worker_tools` lists the tools a gateway forwards to a worker process; every
other tool runs in the gateway. The generated `routing.py` holds both as
data, importing nothing, so a gateway reads it without the SDK:

```python
ROUTES = {"filling_time": "gateway", "mean_load": "worker", ...}
SETS = {"core": ("rectangle_area", "filling_time", "label"), ...}

routing.tools_of("core")       # the tools of a set; ValueError if unknown
routing.forwarded(names)       # those of `names` a gateway forwards
```

Each `contract.Tool` also says `runs` (`gateway` or `worker`), so a wrapper
can forward the call; forwarding itself is the team's.

### A result that may be absent

A tool that looks something up may find nothing, which is an answer, not a
refusal. `optional_result = true` on a tool makes the library's `None` its
result: the tool's `Value` says `optional=True`, and without a wrapper the
tool's signature gives `T | None` (`-> int | None`). With a wrapper, what
a tool gives is the wrapper's (`-> Any`). An operation that is optional and
`or refuses` refuses by raising `ValueError` in the library, since `None` is
then the absent result. The language cannot say yet that an operation's
result may be absent, so this is a profile setting for now.

Tool functions are registered with `structured_output=False`: the result
type in the signature documents the call and gives no output schema.

## The wrapper: what a team adds

qed generates nothing specific to one team: its result envelope, its
disclaimers, its limits on arguments, remote dispatch or concurrency limits
belong in a module the team writes once. The server imports the module named
by `wrapper` and calls, for every tool:

```python
def around(tool, arguments, options, call):
    # tool: contract.Tool (name, title, description, effect, open_world,
    #       runs, parameters and result, each a contract.Value with its
    #       unit, range, decimals, length, size, description and, for the
    #       result, whether it is optional)
    # arguments: the parameters, by their public names
    # options: the profile's options, by name
    # call(arguments): runs the library within the contract, gives its
    #       result; call.context is what the context factory made for this
    #       tool call (None without one)
    result = call(arguments)
    return {"tool": tool.name, "result": result}
```

The wrapper may change the arguments, refuse them (raise `ValueError`), run
the call elsewhere, or shape the result. `create_server(names)` builds a
server with a subset of the tools; `server_of(set)` that of a tool set.

## Checks

- The package is generated in `ruff format` layout at the profile's
  `line_length`, and is clean under ruff's rules (style, imports, bugs,
  security), `mypy --strict` and bandit; `pyproject.toml` names the team's
  modules as first party. `tests/layout.rs` checks it at 88, 100 and 120
  columns, `scripts/check-python-package.sh` on the committed package.
- `cargo test -p qedra-cartridge-python-mcp` regenerates the server of the
  calculator and compares it with `generated/mcp/calculator/python-mcp/`.
- `scripts/check-mcp.sh` checks with plain python3 the contract, the call
  with the context of a tool call, optional results, the routing table and
  the tool sets (`check_contract.py`); then (CI, or any machine with `pip
  install 'mcp>=1.10,<2'`) it imports the server with a made-up library,
  wrapper and context factory, lists its tools, checks that every number has
  a range and every parameter a description, serves a tool set, and calls
  the tools inside and outside their contracts.

## Not yet

- Parameters have no description of their own in the language: the
  description is built from the contract.
- Whether a tool reads or writes, and the Python module of a bridge, are in
  the profile; the language could state them on the operation.
- No path types (files of a workspace): a path is a text with a length.
- Units are those of the model: a client cannot send a value in another
  unit of the same dimension yet.
- A tool gives one value, an object of a class included, but no output
  schema of it, nor of what the wrapper returns.
- Whether a result may be absent is in the profile (`optional_result`): the
  language could say it of the operation (`gives … or nothing`), which needs
  a field of the metamodel's `Operation` and the gate's reading of it.
- The context goes to every tool's library function: no tool can go without
  it, and a library made per request (a class around the workspace) is not
  generated.
- Tool sets, routing and the context are not in the profile metamodel
  (`model/self/profile.tuml`), as the rest of `[mcp]`.
- Errors the SDK finds while validating the input schema are reported by
  the SDK before the wrapper runs.
