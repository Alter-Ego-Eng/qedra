# Constrained writing of models by LLMs (step 63)

Started on 2026-12-26. qed prints its patch grammar for engines that only let an LLM write
what a grammar allows (`qed grammar patch --format gbnf|lark|ebnf`). Three things about it
are untested, and one is a risk.

**Status: 63b done (2026-12-27).** 63a needs no LLM; 63c needs a budget.

- **63a. The exports work where they are used.** Each export is loaded by the engines people
  run (llama.cpp for GBNF; llguidance, whose format is a variant of Lark's; XGrammar), in CI,
  at pinned versions, and must accept every patch of the repository and refuse the broken
  ones. Today only qed's own tests and one Lark check read them. Then the JSON-Schema form of
  a patch (planned since step 5), for services that constrain by schema only.
- **63b. Room to think and to refuse.** A model forced into a grammar from its first word can
  neither reason nor say no. Published work shows both costs: the text a mask lets through is
  not the text the model would have preferred
  ([Grammar-Aligned Decoding](https://arxiv.org/abs/2405.21047)), and a harmless grammar can
  take away a refusal ([CodeSpear](https://arxiv.org/abs/2606.11817)). The recommended form is free text first, then the patch, constrained. `qed
  change` already takes the patch out of an answer with text around it; the guide and the
  exports must offer that form, with a way to answer "this cannot be done, because …"
  that is an answer and not a syntax error.
  **Done on 2026-12-27.** The refusal, `This cannot be done [to Pump and
  Alarm], because:` and its reason on `>` lines, is a class of
  `model/self/patches.tuml`, read and printed from its grammar; `on refuse` ends
  the change loop's state machine in `Refused` (`refuse_ends` in Lean), with
  exit status 3 and the reason in the output and the transcript
  (session `pump-refused`). `qed grammar patch --format gbnf|lark --free-text`
  exports free text, the line `Answer to qed:`, then the constrained patch or
  refusal; `qed change` looks for the same line, from one definition. Two
  answers in one are refused, never chosen between. The prompts say when
  refusing is right. Left: whether models use it well (63c, with a budget), and
  a check that a reason is a good one, which nothing deterministic gives.
- **63c. What a constraint costs.** Masking tokens changes what a model would have said. The
  same requests with no constraint, with free text then the constraint, and with the
  constraint alone: patches that pass the gate, that do what was asked, rounds, tokens.
  Part of the measured comparison (step 16).
- **63d. A grammar is not a permission.** That a patch reads and passes the gate does not say
  that its author may make it. Who may change what is step 61f; the change loop must ask it
  after the gate, whatever the way the patch was written.
