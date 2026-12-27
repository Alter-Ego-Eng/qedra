# Constrained writing of models by LLMs (step 63)

Started on 2026-12-26. qed prints its patch grammar for engines that only let an LLM write
what a grammar allows (`qed grammar patch --format gbnf|lark|ebnf`). When the step began, three
things about it were untested, and one was a risk.

**Status: 63a, 63b and 63d done (2026-12-27).** They needed no LLM; 63c needs a budget.

- **63a. The exports work where they are used.** Each export is loaded by the engines people
  run (llama.cpp for GBNF; llguidance, whose format is a variant of Lark's; XGrammar), in CI,
  at pinned versions, and must accept every patch of the repository and refuse the broken
  ones. Then the JSON-Schema form of a patch (planned since step 5), for services that
  constrain by schema only.
  - **The exports: done (2026-12-27)** (`scripts/check-grammar-engines.py`, CI job `engines`;
    llama.cpp by llama-cpp-python 0.3.38, llguidance 1.11.0, XGrammar 0.2.9; no LLM, a vocabulary of
    the 256 bytes). llguidance's format needed no export of its own. The three engines accept the
    222 patches and refusals of the repository that they should, with and without the names of the
    model, and all 337 different models, read free text before the answer, refuse the wrong ones,
    and agree on 1,242 patches broken at random.
    Found and corrected on the way: llguidance refused every patch at `version 1.`; words could be
    joined (`theorder`), which cost llama.cpp up to 7 s for one token; names could hold words of
    the language, which hid that the grammar did not say `for each slot of the values of the
    start`. Of the broken patches, 49 still pass the grammar and not the parser (163 of 188
    with a space dropped did before).
    *Left:* those 49 (in most, words that are no type read as the name of a kind of text);
    names in the parts of a patch that refer to the model but do not remove or replace (a
    type, an attribute in a rule); the masks of real tokenizers, measured only with words of
    the repository.
  - **The JSON-Schema form: done (2026-12-27).** `qed grammar patch --format json-schema
    [--vocabulary MODEL]`, from `model/self/patches.tuml`: the operations of a patch are data, its
    declarations are sentences in strings. The whole metamodel as data was not chosen:
    a condition is a recursive structure, which Claude's service refuses, and people
    would no longer read what the LLM wrote. The answer has room for a refusal
    (63b). It is read wherever a patch is, by printing it as text; problems point into the
    JSON; `qed patch` prints either form. CI validates every patch of the repository
    with an independent validator ([guide](../guide/patches.md#a-patch-as-json)). Left: no service has been
    called with the schema (63c needs a budget), the Claude source of `qed change`
    does not send it, and `qed fix --patch` takes only the text form.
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
  **Done on 2026-12-27**, with 61f: a patch that passes the gate and that [the
  policy](../guide/ownership.md) lets nobody make alone ends the loop in the state `Awaiting`
  (`check_awaits` in Lean), with exit status 4, what it needs, and the patch. The tool `may`
  tells an agent early, and no tool takes an approval.
