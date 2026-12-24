# Design tokens

A design system states its colours, type, spacing and motion as **design
tokens**. Teams exchange them in the format of the W3C Design Tokens
Community Group (DTCG): JSON groups of tokens, each with a `$value` and a
`$type`, where a value may be an alias of another token (`{color.brand}`).
qed lifts such a file into a model of [instances](instances.md) of its design
classes, and checks what a reviewer would otherwise check by eye: every alias
names a token, no alias leads back to itself, every colour is a colour, and
the text and background pairs the file declares can be read (WCAG 2.2
contrast). This is the first part of roadmap step 51.

```text
qed lift --tokens FILE.json... [--theme NAME=FILE.json]... [--model NAME]
         [--out MODEL.tuml | --check] [--format text|json]
```

- Without `--out`, the model is printed and the problems go to standard
  error; with `--out`, the model is written (with the design classes,
  `design.tuml`, beside it when the directory has none, so that `qed check
  MODEL.tuml` reads it) and the problems are printed; `--check` only
  checks.
- The command fails when there is an error. The model is written unless an
  error makes it impossible to write (an alias to nothing, a cycle, a value
  that is not one): a contrast failure is written, and the gate rejects it
  again (below).
- `--model NAME` names the model; by default, the first file's name
  (`brand.tokens.json` gives `BrandTokens`).

## What is read

- **Groups and tokens.** A token is an object with `$value`; everything else
  is a group. `$type` is the token's own or the nearest group's above it; an
  alias without a type takes the type of the token it ends at. `$description`
  is kept. Names with `.`, `{` or `}` (which DTCG forbids, as aliases could
  not name them) are read, with a warning.
- **Types.** `color`, `dimension` (`px`, `rem`), `duration` (`ms`, `s`),
  `number`, `fontFamily` (a name or a list), `fontWeight` (1 to 1000, or a
  name), `cubicBezier`, and the composite types (`strokeStyle`, `border`,
  `transition`, `shadow`, `gradient`, `typography`), kept as compact JSON
  whose aliases are checked. Dimensions and durations are read in both forms
  of the format: `{"value": 16, "unit": "px"}` and `"16px"`.
- **Colours.** `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, and the object form
  `{"colorSpace": "srgb", "components": [r, g, b], "alpha": a}`; another
  colour space is read through its `hex` fallback. A colour is written
  `#rrggbb` (`#rrggbbaa` when translucent), with its channels.
- **Themes.** Tokens below a group named `light`, `dark` or `high-contrast`
  belong to that theme, and so do all the tokens of a file given with
  `--theme NAME=FILE.json`. Tokens of no theme hold in every theme.
- **Aliases.** `{a.b.c}` names the token of that path; failing that, the
  token of that path without its theme group, in the alias's own theme
  (`{color.text}` written in the dark group names `color.dark.text`), or of
  no theme.

## Declaring text and background pairs

The pairs whose contrast is checked are declared in the file's root
`$extensions`, under `org.qedra.contrast` (the DTCG place for a tool's own
data, so other tools ignore it):

```json
{
  "$extensions": {
    "org.qedra.contrast": [
      { "text": "{color.ink}", "background": "{color.paper}" },
      { "text": "{color.link}", "background": "{color.paper}", "large": true },
      { "text": "{color.ink}", "background": "{color.card}", "minimum": 7 }
    ]
  }
}
```

- The pairs may also be in a file of their own, given with the token files
  (`qed lift --tokens tokens.json pairs.json`): a file with only
  `$extensions` leaves a token file someone else maintains unchanged.
- `text` and `background` name tokens as aliases do. A pair written with
  paths without a theme (`{color.ink}`) is checked in **every theme**: with
  `color.light.ink` on `color.light.paper`, then with `color.dark.ink` on
  `color.dark.paper`. A theme that lacks one of the tokens is reported
  (warning `DT.Pair`).
- Normal text needs 4.5:1, large text (`"large": true`: at least 18 point,
  or 14 point bold) 3:1 (WCAG 2.2, success criterion 1.4.3). `minimum` asks
  for more (7 is level AAA), never for less.
- The ratio is computed from the colours at the ends of the alias chains, a
  translucent text colour laid over its background; a translucent
  background is not checked (warning), as its contrast depends on what is
  below it. Ratios are rounded down to hundredths: 4.499 does not pass 4.5.

## The checks

Each problem names the token's path, the rule, and a fix, in the format of
`qed check` (`--format json` gives the same objects as the gate's
diagnostics, with their `location` in the JSON file):

```text
broken.tokens.json:4:5: error[DT.Alias] org.qedra.contrast[0]: the pair's {color.paper} names no token
  hint: name a token of the files, its groups and name separated by dots
broken.tokens.json:11:5: error[DT.Alias] color.button: the alias {color.brand-bleu} names no token
  hint: did you mean {color.brand-blue}?
broken.tokens.json:13:5: error[DT.Cycle] color.ebb: the aliases form a cycle: color.ebb → color.flow → color.tide → color.ebb
  hint: give color.ebb a value instead of an alias
broken.tokens.json:15:5: error[DT.Colour] color.rust: not a valid color: "#12345" has 5 digits; a colour has 3, 4, 6 or 8
  hint: write it as #rrggbb (or #rrggbbaa), or as {"colorSpace": "srgb", "components": [r, g, b]}
4 errors
```

and, for a pair that cannot be read:

```text
faded.tokens.json:4:5: error[DT.Contrast] org.qedra.contrast[0]: color.caption on color.surface: contrast 2.61:1, below the 4.5:1 that normal text needs (WCAG 2.2, 1.4.3)
  hint: make color.caption #767676 (contrast 4.54:1), or change the background color.surface
```

The files are [`model/fixtures/tokens/`](../../model/fixtures/tokens/), the
tests `crates/harness/tests/tokens.rs`.

| Rule | Checks |
| --- | --- |
| DT.Alias | an alias (also inside a composite value, and in a pair) names a token, and only one |
| DT.Cycle | no chain of aliases leads back to where it started |
| DT.Type | every token has a DTCG type, and an alias has the type of the token it ends at |
| DT.Colour | a colour value is a valid colour |
| DT.Value | another value has the shape of its type (dimensions in `px` or `rem`, durations in `ms` or `s`) |
| DT.Pair | a pair is declared well, names two colours, and is checked in every theme (warning) |
| DT.Contrast | the pair's contrast ratio reaches its minimum; the fix is the nearest text colour (moved towards black or white) that does |
| DT.Name | (warning) a name has `.`, `{` or `}` |

## The model

The lifted model uses the design classes `Design`
([`model/fixtures/design.tuml`](../../model/fixtures/design.tuml)): a
`DesignSystem` with its `Theme`s, a `Token` per token (its path, its kind, its
value in canonical form, the channels of a colour, its theme, and the token an
alias names, as a link), and a `ContrastPair` per pair and theme with its
ratio in hundredths:

```text
Model HarbourTokens, version 1, uses Design.

The Token ColorLightLink has:
  - path: "color.light.link"
  - kind: Colour
  - theme: Light
  - target: ColorLightAccent

The ContrastPair LightColorInkOnColorPaper has:
  - ratio: 1480
  - foreground: ColorLightInk
  - background: ColorLightPaper
  - shown in: Light
```

The gate checks the model as any model of instances. Its rule

```tuml
Model Contrast, version 1.

A ContrastPair has:
  - large: boolean, initially false
  - minimum: integer from 300 to 700, initially 450
  - ratio: integer from 100 to 2100

Rule "text is readable on its background" for a ContrastPair:
  the ratio is at least the minimum.
```

rejects a pair that does not reach its minimum (`I.Rule`), so a lifted model
that fails contrast does not pass `qed check` either, and an alias written as
a link must name an instance that exists (`I.Object`).

## Where the checks live, and what comes next

The checks above run in Rust, in the lift (`crates/harness/src/tokens/`).
They are decidable, and qed's checks belong in the Lean gate with their rules
in the catalogue (`model/self/diagnostics.tuml`, `qed rules`); until a token
gate is written, only the contrast verdict is re-checked by Lean (`I.Rule` on
the computed ratio). Still to do:
- the design classes move to `model/self/design.tuml` through a recorded
  patch session, and the `DT.*` rules into the catalogue;
- a Lean checker for aliases, cycles, colours and the contrast computation
  itself, on the model of instances;
- the rest of step 51: CSS custom properties and Style Dictionary, scales
  (every dimension from the spacing and type scales), components and their
  states.
