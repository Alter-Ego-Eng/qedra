# Coding agents

qed is meant to be used by LLM coding agents (Claude Code, Gemini CLI, Codex
and others) as much as by people, with the same guarantees: an agent changes
a model only through a patch the grammar and the Lean gate check, and never
edits generated files. Four pieces make that the easy path:

| Piece | What it is |
| --- | --- |
| MCP server | `qed mcp`: tools `context`, `grammar`, `check`, `apply`, `apply_all`, `review`, `render`, `generate`, `lift`, `conform`, `complete`, `ask`, `may`, `plan`, each running the matching `qed` command on paths inside the project |
| Instructions | one source, [`integrations/instructions.md`](../../integrations/instructions.md), sent by the server at start-up and rendered by `qed agent-files` as a Claude Code skill, [`AGENTS.md`](../../integrations/AGENTS.md) and `GEMINI.md` (CI checks they are current) |
| Guard | `qed guard`, a hook on the agent's file edits: it refuses edits of `generated/` and of existing models, with the reason and the tool to use instead |
| Change loop | `qed change --command CMD` drives any agent or LLM client as a patch source, round after round, with every problem fed back ([The change loop](change-loop.md)) |

There is no retrieval index (RAG): `qed context` gives the model at the
detail an agent needs, and the grammar carries the model's own names, so the
context is complete and deterministic. For one fact, `ask` answers a
[question](questions.md) (`Which rules read the rate of a Pump?`) with the
model's own sentences, in a few lines.

## Claude Code

The repository is a plugin marketplace. With `qed` on `PATH`:

```text
/plugin marketplace add Alter-Ego-Eng/qedra
/plugin install qedra@qedra
```

The plugin ([`integrations/claude-code`](../../integrations/claude-code))
starts `qed mcp`, adds the `qed` skill, and installs the guard as a
`PreToolUse` hook on `Edit`, `Write`, `MultiEdit` and `NotebookEdit`.

## Gemini CLI

The extension ([`integrations/gemini`](../../integrations/gemini)) starts
`qed mcp` and loads `GEMINI.md`: install it from that directory with
`gemini extensions install`.

## Codex and other agents

Copy [`integrations/AGENTS.md`](../../integrations/AGENTS.md) into the
project and register the server, for Codex in `~/.codex/config.toml`:

```toml
[mcp_servers.qed]
command = "qed"
args = ["mcp"]
```

Any MCP client works the same way (`command: qed`, `args: [mcp]`).

## What an agent may do

A project can keep [a policy of who may change what](ownership.md). The tool `may` tells an agent, before it works long on
a change, whose approval it needs; `apply` and `review` say it again. No tool takes an
approval, and an agent never approves its own change. That holds only as far as identities are checked: on a
developer's machine an agent that may write files may write any of them.

## Before asking a person

The tool `plan` says [what a patch will do](plan.md) before it is applied, and starts with a summary for a
person. The instructions ask an agent to show that summary as it is when it asks for a decision, not a
summary of its own.

## The guard

`qed guard` reads the hook's JSON on standard input. It refuses (exit 2,
reason on standard error) an edit of a file under `generated/`, or of an
existing `.tuml` model; writing a new model, patches, and everything else is
allowed. `QED_GUARD_EXEMPT` lists path prefixes, separated by `:`, whose
models may be edited as text (fixtures, for example). It is a guardrail
against mistakes, not a security boundary: the gate and CI remain the checks.

## qed's own repository

qed is developed with these tools ([`.mcp.json`](../../.mcp.json),
[`.claude/settings.json`](../../.claude/settings.json)). Its metamodels
(`model/self/`) and example models (`model/domain/`) change through patches;
target models, recorded sessions and fixtures are exempt. The tools are a
pinned copy (`scripts/pin-qed.sh` copies the current build into
`.qed-pinned/`), so a half-finished change in the working tree never breaks
the agent's own tools.
