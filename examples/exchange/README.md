# A generator of one's own, written in qed

A small project that uses qed as any project outside its repository would. It
has a file format of its own, numbered records that refer to each other, and
three things to do with it:

- write a file from a model ([`exchange.toml`](exchange.toml), a profile
  with a cartridge written in qed: nothing is compiled);
- read a file another program wrote ([`data/stock.cat`](data/stock.cat));
- change some of its records and leave every other byte as it was
  ([`data/edits.json`](data/edits.json)).

| Directory | Holds |
| --- | --- |
| `metamodels/` | what a file says (`catalogue.tuml`), and the cartridge's settings (`options.tuml`) |
| `grammars/` | how it is written: one grammar prints, reads and edits it |
| `transformations/` | how a model's instances become records |
| `models/` | a model to generate from |
| `data/` | a file and its edits, with what they give |
| `generated/` | what `qed gen` writes, committed and compared in CI |

```sh
qed cartridge-test --profile-file exchange.toml --model models/market.tuml
qed gen --profile-file exchange.toml --model models/market.tuml --out generated
FORMAT="--grammar grammars/catalogue.print.ebnf --metamodel metamodels/catalogue.tuml"
qed read data/stock.cat $FORMAT
qed read data/stock.cat $FORMAT --record '#10'
qed edit data/stock.cat $FORMAT --edits data/edits.json --out edited.cat
```

The guide explains each part:
[A cartridge of your own, in qed](../../docs/guide/own-cartridge.md).
`scripts/check-exchange.sh` runs all of it in qed's CI.
