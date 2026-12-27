# Constrained writing of models by LLMs (step 63)

Started on 2026-12-26. qed prints its patch grammar for engines that only let an LLM write
what a grammar allows (`qed grammar patch --format gbnf|lark|ebnf`). When the step began, three
things about it were untested, and one was a risk.

**Status: in progress.** The exports of 63a are done; 63a and 63b need no LLM, the rest needs a
budget.

- **63a. The exports work where they are used.** Each export is loaded by the engines people
  run (llama.cpp for GBNF; llguidance, whose format is a variant of Lark's; XGrammar), in CI,
  at pinned versions, and must accept every patch of the repository and refuse the broken
  ones. Then the JSON-Schema form of a patch (planned since step 5), for services that
  constrain by schema only.
  **The exports, done 2026-12-27** (`scripts/check-grammar-engines.py`, CI job `engines`;
  llama.cpp by llama-cpp-python 0.3.38, llguidance 1.11.0, XGrammar 0.2.9; no LLM, a vocabulary of
  the 256 bytes). llguidance's format needed no export of its own. The three engines accept the
  211 patches of the repository that they should, with and without the names of the model, and
  all 329 different models, refuse the wrong ones, and agree on 1,176 patches broken at random.
  Found and corrected on the way: llguidance refused every patch at `version 1.`; words could be
  joined (`theorder`), which cost llama.cpp up to 7 s for one token; names could hold words of
  the language, which hid that the grammar did not say `for each slot of the values of the
  start`. Of the broken patches, 45 still pass the grammar and not the parser (163 of the 188
  with a space dropped did before).
  *Left:* those 45 (in most, words that are no type read as the name of a kind of text); names in the parts of a patch that refer to the
  model but do not remove or replace (a type, an attribute in a rule); the masks of real
  tokenizers, measured only with words of the repository.
- **63b. Room to think and to refuse.** A model forced into a grammar from its first word can
  neither reason nor say no. Published work shows both costs: the text a mask lets through is
  not the text the model would have preferred
  ([Grammar-Aligned Decoding](https://arxiv.org/abs/2405.21047)), and a harmless grammar can
  take away a refusal ([CodeSpear](https://arxiv.org/abs/2606.11817)). The recommended form is free text first, then the patch, constrained. `qed
  change` already takes the patch out of an answer with text around it; the guide and the
  exports must offer that form, with a way to answer "this cannot be done, because …"
  that is an answer and not a syntax error.
- **63c. What a constraint costs.** Masking tokens changes what a model would have said. The
  same requests with no constraint, with free text then the constraint, and with the
  constraint alone: patches that pass the gate, that do what was asked, rounds, tokens.
  Part of the measured comparison (step 16).
- **63d. A grammar is not a permission.** That a patch reads and passes the gate does not say
  that its author may make it. Who may change what is step 61f; the change loop must ask it
  after the gate, whatever the way the patch was written.
