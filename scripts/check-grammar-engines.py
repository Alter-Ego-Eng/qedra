#!/usr/bin/env python3
"""The exported patch grammars work in the engines that constrain what an LLM
writes (step 63a): llama.cpp and XGrammar read `--format gbnf`, llguidance
reads `--format lark`. No LLM and no model weights: each text is fed byte by
byte through the engine's own matcher, with a vocabulary of the 256 bytes made
here.

  check-grammar-engines.py QED PATCH_READS [--broken N] [--measure]

QED is the qed binary, PATCH_READS the example `patch-reads` of the crate
`tuml` (qed's own patch parser). Checked, with the general grammar and with
the one that carries the names of the model a patch changes:
- every engine loads the grammar (and that of models, which accepts every
  model of the repository);
- every engine accepts every patch of the repository that qed reads, and
  refuses the wrong ones listed here;
- on patches broken at random (N for each, always the same ones), no engine
  refuses with the general grammar a text that qed reads; the engines say the
  same; and the grammar with names accepts nothing the general one refuses;
- answers that say no, and free text before the answer (`--free-text`).

Texts the grammar allows and qed's parser refuses are counted by reason, not
failed: the grammar is wider than the language where a grammar cannot say it.
`--measure` prints instead what loading a grammar and asking for the next
token cost, in CPU time, with a vocabulary of the repository's
own words. Needs `pip install -r scripts/engines-tools.txt`."""
import collections, ctypes, glob, json, math, multiprocessing, os, random, re
import subprocess, sys, tempfile, time

BYTES = [bytes([b]) for b in range(256)]


class LlamaCpp:
    """llama.cpp's grammar sampler, through its Python package. The matcher
    wants a tokenizer, so a model file with a vocabulary of bytes and no
    weights is written, and only its vocabulary read."""
    name, format = "llama.cpp", "gbnf"

    def __init__(self, pieces=BYTES):
        import gguf, llama_cpp
        self.api = llama_cpp
        self.quiet = llama_cpp.llama_log_callback(lambda *_: None)
        llama_cpp.llama_log_set(self.quiet, None)
        self.eos = len(pieces)
        plain = [p.decode().replace(" ", "\u2581") for p in pieces[256:]]
        path = os.path.join(tempfile.mkdtemp(), "bytes.gguf")
        w = gguf.GGUFWriter(path, "llama")
        kinds = gguf.TokenType
        w.add_tokenizer_model("llama")
        w.add_token_list([f"<0x{b:02X}>" for b in range(256)] + plain + ["</s>", "<s>", "<unk>"])
        w.add_token_scores([0.0] * (self.eos + 3))
        w.add_token_types([kinds.BYTE] * 256 + [kinds.NORMAL] * len(plain)
                          + [kinds.CONTROL] * 2 + [kinds.UNKNOWN])
        w.add_eos_token_id(self.eos)
        w.add_bos_token_id(self.eos + 1)
        w.add_unk_token_id(self.eos + 2)
        w.write_header_to_file()
        w.write_kv_data_to_file()
        w.write_tensors_to_file()
        w.close()
        options = llama_cpp.llama_model_default_params()
        options.vocab_only = True
        self.model = llama_cpp.llama_model_load_from_file(path.encode(), options)
        if not self.model:
            sys.exit("llama.cpp does not load a vocabulary of bytes")
        self.vocab = llama_cpp.llama_model_get_vocab(self.model)

    def compile(self, grammar):
        g = self.api.llama_sampler_init_grammar(self.vocab, grammar.encode(), b"root")
        if not g:
            raise ValueError("llama.cpp refuses the grammar")
        return g

    def refused_at(self, g, data):
        api = self.api
        api.llama_sampler_reset(g)
        one = (api.llama_token_data * 1)()
        array = api.llama_token_data_array(one, 1, -1, False)
        for i, token in enumerate([*data, self.eos]):
            one[0].id, one[0].logit, one[0].p = token, 0.0, 0.0
            array.size = 1
            # The sampler takes a token it does not allow as an internal
            # error: ask first whether it does.
            api.llama_sampler_apply(g, ctypes.byref(array))
            if one[0].logit == -math.inf:
                return i
            if token != self.eos:
                api.llama_sampler_accept(g, token)
        return None

    def masks(self, g, tokens):
        """The whole vocabulary asked about before each token, as when an LLM
        writes: the CPU time of each step."""
        api, n = self.api, self.eos + 1
        api.llama_sampler_reset(g)
        every = (api.llama_token_data * n)()
        for token in tokens:
            for i in range(n):
                every[i].id, every[i].logit = i, 0.0
            array = api.llama_token_data_array(every, n, -1, False)
            start = time.process_time()
            api.llama_sampler_apply(g, ctypes.byref(array))
            api.llama_sampler_accept(g, token)
            yield time.process_time() - start


class LlGuidance:
    name, format = "llguidance", "lark"

    def __init__(self, pieces=BYTES):
        import llguidance
        from llguidance import TokenizerWrapper

        class Tokenizer:
            eos_token_id, bos_token_id = len(pieces), None
            tokens, special_token_ids = [*pieces, b"<eos>"], [len(pieces)]

            def __call__(self, text):
                return list(text if isinstance(text, bytes) else text.encode())

        self.api = llguidance
        self.tokenizer = llguidance.LLTokenizer(TokenizerWrapper(Tokenizer()))

    def compile(self, grammar):
        wrong, messages = self.api.LLMatcher.validate_grammar_with_warnings(grammar, self.tokenizer)
        if wrong:
            raise ValueError("; ".join(messages))
        m = self.api.LLMatcher(self.tokenizer, grammar, log_level=0)
        if m.is_error():
            raise ValueError(m.get_error())
        return m

    def refused_at(self, compiled, data):
        m = compiled.deep_copy()
        n = m.try_consume_tokens(list(data))
        if m.is_error():
            raise ValueError(m.get_error())
        return None if n == len(data) and m.is_accepting() else n

    def masks(self, compiled, tokens):
        m = compiled.deep_copy()
        for token in tokens:
            start = time.process_time()
            m.compute_bitmask()
            assert m.consume_token(token), m.get_error()
            yield time.process_time() - start


class XGrammar:
    name, format = "XGrammar", "gbnf"

    def __init__(self, pieces=BYTES):
        import xgrammar
        self.api, self.eos = xgrammar, len(pieces)
        info = xgrammar.TokenizerInfo([*pieces, b"</s>"], stop_token_ids=[self.eos])
        self.compiler = xgrammar.GrammarCompiler(info, max_threads=1, cache_enabled=False)

    def compile(self, grammar):
        try:
            return self.compiler.compile_grammar(self.api.Grammar.from_ebnf(grammar))
        except RuntimeError as e:
            raise ValueError(str(e)) from e

    def refused_at(self, compiled, data):
        m = self.api.GrammarMatcher(compiled)
        for i, token in enumerate([*data, self.eos]):
            if not m.accept_token(token):
                return i
        return None

    def masks(self, compiled, tokens):
        m = self.api.GrammarMatcher(compiled)
        mask = self.api.allocate_token_bitmask(1, self.eos + 1)
        for token in tokens:
            start = time.process_time()
            m.fill_next_token_bitmask(mask)
            assert m.accept_token(token)
            yield time.process_time() - start


ENGINES = [LlamaCpp, LlGuidance, XGrammar]


# An answer that says no, and free text before the answer (step 63b), with the
# names of the shop. `scripts/check-grammar.py` has more of them.
REMOVE, NO = "Patch for Shop, version 1.\nRemove Customer.\n", \
    "This cannot be done to Order and Customer, because:\n> The model says nothing of it.\n"
ANSWER = "Answer to qed:\n"
SAYING_NO = [
    ("a refusal", NO, True),
    ("a refusal without names", "This cannot be done, because:\n> No.\n", True),
    ("a refusal without a reason", "This cannot be done, because:\n", False),
    ("a refusal about what the model has not", "This cannot be done to Battery, because:\n> No.\n", False),
    ("a patch then a refusal", REMOVE + NO, False),
]
FREE_TEXT = [
    ("the answer alone", ANSWER + REMOVE, True),
    ("free text, then a patch", "The customer goes: it's unused.\n\n" + ANSWER + REMOVE, True),
    ("free text, then a refusal", "Hmm.\n  Answer to qed: \t\n" + NO, True),
    ("the delimiter inside lines of the free text",
     'I end with "Answer to qed:".\n> Answer to qed:\nAnswer to qed: soon\nAnswer to\n' + ANSWER + REMOVE, True),
    ("a draft in the free text", REMOVE + "No.\n" + ANSWER + NO, True),
    ("no delimiter", "Here it is.\n" + REMOVE, False),
    ("the delimiter twice", ANSWER + "So:\n" + ANSWER + REMOVE, False),
    ("free text after the answer", ANSWER + REMOVE + "It does what was asked.\n", False),
    ("nothing after the delimiter", "Hmm.\n" + ANSWER, False),
]


def grammar(qed, form, model=None, start="patch", flags=()):
    names = ["--vocabulary", model] if model else []
    return subprocess.run([qed, "grammar", start, "--format", form, *names, *flags],
                          check=True, capture_output=True, text=True).stdout


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


Text = collections.namedtuple("Text", "label text model kind")


def patches():
    """Every patch of the repository, with the model it changes when that is
    known to be a file here."""
    named = {}
    for path in sorted(glob.glob("model/domain/*.tuml") + glob.glob("bindings/changes/*.tuml")):
        head = re.match(r"Model (\w+), version (\d+)\.", read(path))
        if head:
            named.setdefault(head.groups(), path)

    def by_name(text):
        head = re.match(r"\s*Patch for (\w+), version (\d+)\.", text)
        return named.get(head.groups()) if head else None

    for path in sorted(glob.glob("model/sessions/*/round-*.tpatch")):
        model = read(os.path.join(os.path.dirname(path), "model")).strip()
        yield Text(path, read(path), model, "patch")
    for path in sorted(glob.glob("model/patches/*.tpatch") + glob.glob("bindings/changes/patch-*")):
        text = read(path)
        yield Text(path, text, by_name(text), "patch")
    for path in ["README.md", *sorted(glob.glob("docs/**/*.md", recursive=True))]:
        # Blocks nested in a ```` fence are examples of output.
        text = re.sub(r"````.*?````", "", read(path), flags=re.S)
        for i, m in enumerate(re.finditer(r"^```tpatch\n(.*?)```", text, re.S | re.M)):
            yield Text(f"{path} block {i + 1}", m.group(1), by_name(m.group(1)), "patch")


def broken(patch, count):
    """`count` texts made from a patch by one small change: a word dropped,
    doubled, exchanged with the next or replaced by another of the patch, the
    end cut off, or the space between two words dropped."""
    pieces = re.findall(r'"[^"\n]*"|>[^\n]*|\w+|\s+|[^\w\s]', patch.text)
    words = [i for i, p in enumerate(pieces) if not p.isspace()]
    spaces = [i for i in words if pieces[i + 1:i + 2] == [" "] and pieces[i].isalpha() and pieces[i + 2].isalnum()]
    rng = random.Random(patch.label)
    for n in range(count):
        p, i = list(pieces), rng.randrange(len(words) - 1)
        at, after = words[i], words[i + 1]
        how, kind = rng.randrange(6), "broken"
        if how == 0:
            p[at] = ""
        elif how == 1:
            p[at] += " " + p[at]
        elif how == 2:
            p[at], p[after] = p[after], p[at]
        elif how == 3:
            p[at] = pieces[rng.choice(words)]
        elif how == 4:
            del p[after:]
        else:
            p[rng.choice(spaces) + 1], kind = "", "joined"
        yield Text(f"{patch.label}, {kind} ({n + 1})", "".join(p), patch.model, kind)


SHOP = "model/domain/shop.tuml"
# Texts no engine may accept, the second list with the names of the shop.
WRONG = [Text(label, text, SHOP, "wrong") for label, text in [
    ("an unknown operation", "Patch for Shop, version 1.\nDelete Order.\n"),
    ("no operation", "Patch for Shop, version 1.\n"),
    ("no version", "Patch for Shop.\nRemove Order.\n"),
    ("words before the patch", "Here is the patch:\nPatch for Shop, version 1.\nRemove Order.\n"),
    ("an attribute without a type", "Patch for Shop, version 1.\nAdd:\n  A Box has:\n    - size\n"),
    ("an unfinished sentence", "Patch for Shop, version 1.\nRemove Order"),
    ("text not closed", 'Patch for Shop, version 1.\nRemove requirement "R1.\n'),
    ("a description that does not start a line",
     "Patch for Shop, version 1.\nAdd:\n  A Box has:\n    - size: integer > How big.\n"),
]] + [Text(label, text, SHOP, "wrong name") for label, text in [
    ("an attribute the model has not", "Patch for Shop, version 1.\nRemove from an Order:\n  - discount\n"),
    ("a class the model has not", "Patch for Shop, version 1.\nRemove Invoice.\n"),
    ("another version", "Patch for Shop, version 2.\nRemove Customer.\n"),
    ("another model", "Patch for Pump, version 1.\nRemove Customer.\n"),
]]


def narrower(text):
    """Whether the grammar refuses on purpose something in a text that qed's
    parser reads: a word with no space after a comma, a colon or a dash; a name
    with a capital inside (`optionalUnit`), which is never the name of anything;
    a state machine replaced without its states, which is refused when the
    patch is applied."""
    bare = re.sub(r'"[^"\n]*"|>[^\n]*', '""', text)
    return re.search(r"[,:\-]\w|\b[a-z]\w*[A-Z]", bare) or any(
        re.match(r"Replace\s*:", part)
        and re.search(r"State machine [^:]*:\s*(>[^\n]*\s*)*(- (on|after)|\Z|[A-Z])", part)
        for part in re.split(r"^(?=[A-Z])", text, flags=re.M))


_engine = {}


def judge(task):
    """What one engine says of texts, with one grammar: for each, None when it
    accepts, or the byte it refuses."""
    index, text, inputs = task
    engine = _engine.get(index) or _engine.setdefault(index, ENGINES[index]())
    try:
        compiled = engine.compile(text)
        return [engine.refused_at(compiled, t.encode()) for t in inputs]
    except ValueError as e:
        return str(e)


def where(text, at):
    data = text.encode()
    before, after = data[:at].decode(errors="replace"), data[at:].decode(errors="replace")
    return f"{before[-50:]!r} <> {after[:30]!r}"


def pieces_of_the_repository(count):
    """A vocabulary like a tokenizer's: the bytes, then the most frequent words
    of the repository, with and without a space before."""
    words = collections.Counter()
    for path in glob.glob("docs/**/*.md", recursive=True) + glob.glob("**/*.tuml", recursive=True) \
            + glob.glob("crates/*/src/**/*.rs", recursive=True):
        words.update(w for w in re.findall(r" ?[A-Za-z]{2,}|  +", read(path)))
    return BYTES + [w.encode() for w, _ in sorted(words.items(), key=lambda x: (-x[1], x[0]))][:count - 256]


def measure(qed):
    pieces = pieces_of_the_repository(32000)
    number = {p: i for i, p in reversed(list(enumerate(pieces)))}

    def tokens(text):
        for w in re.findall(rb" ?[A-Za-z]{2,}|  +|.", text.encode(), re.S):
            yield from [number[w]] if w in number else w
    small, big = "model/sessions/shop-refunds", "model/sessions/self-commands-rebase"
    print(f"{len(pieces)} pieces; CPU milliseconds")
    for engine in ENGINES:
        e = engine(pieces)
        for title, model, patch in [
                ("no names", None, small),
                ("the names of the shop", SHOP, small),
                ("no names", None, big),
                ("the names of commands.tuml", f"{big}/before.tuml", big)]:
            text = grammar(qed, engine.format, model)
            start = time.process_time()
            compiled = e.compile(text)
            load = time.process_time() - start
            steps = sorted(e.masks(compiled, list(tokens(read(f"{patch}/round-1.tpatch")))))
            print(f"{e.name:10} {title:28} grammar {len(text) // 1024:4} KB  load {load * 1000:8.1f}  "
                  f"{len(steps):5} tokens: median {steps[len(steps) // 2] * 1000:7.3f}  "
                  f"mean {sum(steps) / len(steps) * 1000:7.3f}  most {steps[-1] * 1000:7.2f}", flush=True)


def main():
    args = sys.argv[1:]
    qed, reads = args[0], args[1]
    if "--measure" in args:
        return measure(qed)
    count = int(args[args.index("--broken") + 1]) if "--broken" in args else 6
    corpus = list(patches())
    texts = corpus + WRONG + [b for p in corpus if len(p.text) < 6000 for b in broken(p, count)]
    errors = json.loads(subprocess.run([reads], input=json.dumps([t.text for t in texts]), check=True,
                                       capture_output=True, text=True).stdout)
    # An answer that says no is read too, and is not a patch.
    errors = [None if e and "an answer that says no" in e else e for e in errors]

    # The work, cut in parts of one engine, one grammar and some texts.
    every = list(range(len(texts)))
    groups = {None: every}
    for i in every:
        if texts[i].model:
            groups.setdefault(texts[i].model, []).append(i)
    keys, tasks = [], []
    for n, engine in enumerate(ENGINES):
        for model, group in groups.items():
            text = grammar(qed, engine.format, model)
            for at in range(0, len(group), 60):
                keys.append((engine.name, model, group[at:at + 60]))
                tasks.append((n, text, [texts[i].text for i in group[at:at + 60]]))
    # The grammar of whole models, on each different model of the repository:
    # longer texts, and more of the language, than the patches.
    models = {read(m): m for m in sorted(glob.glob("model/**/*.tuml", recursive=True), reverse=True)
              if read(m).startswith("Model ")}
    whole = [(m, t) for t, m in models.items()]
    for n, engine in enumerate(ENGINES):
        text = grammar(qed, engine.format, start="model")
        for at in range(0, len(whole), 10):
            keys.append((engine.name, "a model", whole[at:at + 10]))
            tasks.append((n, text, [t for _, t in whole[at:at + 10]]))
        for cases, flags in [(SAYING_NO, []), (FREE_TEXT, ["--free-text"])]:
            keys.append((engine.name, "an answer", cases))
            tasks.append((n, grammar(qed, engine.format, SHOP, flags=flags), [t for _, t, _ in cases]))
    with multiprocessing.Pool() as pool:
        answers = pool.map(judge, tasks, chunksize=1)

    failures = []
    said = collections.defaultdict(dict)
    for (engine, model, group), answer in zip(keys, answers):
        if isinstance(answer, str):
            failures.append(f"{engine}, {model or 'no names'}: {answer[:600]}")
        elif model == "a model":
            failures += [f"{engine} refuses {m} at {where(t, a)}"
                         for (m, t), a in zip(group, answer) if a is not None]
        elif model == "an answer":
            failures += [f"{engine} {'refuses' if ok else 'accepts'} {label}"
                         for (label, _, ok), a in zip(group, answer) if (a is None) != ok]
        else:
            for i, a in zip(group, answer):
                said[i, model is not None][engine] = a

    wider, examples = collections.Counter(), {}
    for i, (t, error) in enumerate(zip(texts, errors)):
        general, named = said[i, False], said[i, True]
        reads_it = error is None and not narrower(t.text)
        for names, answers in [("no names", general), (t.model, named)]:
            accepting = [e for e, a in answers.items() if a is None]
            refusing = [f"{e} at {where(t.text, a)}" for e, a in answers.items() if a is not None]
            must = reads_it and (answers is general or t.kind == "patch" and "Written against" not in t.text)
            if must and refusing:
                failures.append(f"{names}: refused, and qed reads it: {t.label}: {'; '.join(refusing)}")
            if accepting and (t.kind == "wrong" or t.kind == "wrong name" and answers is named):
                failures.append(f"{names}: {', '.join(accepting)} accept {t.label}")
            if accepting and refusing:
                failures.append(f"{names}: {', '.join(accepting)} accept {t.label}, not {'; '.join(refusing)}")
        for e, a in named.items():
            if a is None and general.get(e) is not None:
                failures.append(f"{t.model}: {e} accepts {t.label} with names and not without")
        if error is not None and None in general.values():
            reason = re.sub(r"found .*", "found …", re.sub(r"^.*?column \d+: ", "", error)).split(": ")[0]
            wider[t.kind, reason] += 1
            examples.setdefault((t.kind, reason), f"{t.label}: {error[:150]}")

    for f in failures[:60]:
        print(f"FAIL: {f}")
    for kind, what in [("patch", "patches of the repository"), ("broken", "broken patches"),
                       ("joined", "patches with a space dropped")]:
        of = [i for i in every if texts[i].kind == kind]
        good = sum(errors[i] is None for i in of)
        allowed = sum(None in said[i, False].values() for i in of)
        both = sum(errors[i] is not None and None in said[i, False].values() for i in of)
        print(f"{len(of)} {what}: qed reads {good}, the grammar allows {allowed}, {both} of them qed refuses")
        for (k, reason), n in wider.most_common():
            if k == kind:
                print(f"  {n:4} {reason}   ({examples[k, reason]})")
    print(f"{len(ENGINES)} engines, {len(groups)} grammars each, {len(WRONG)} wrong patches, {len(whole)} models, {len(failures)} failures")
    return len(failures) > 0


if __name__ == "__main__":
    sys.exit(main())
