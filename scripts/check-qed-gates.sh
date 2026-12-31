#!/usr/bin/env bash
# The checks of CI's `verify` job that only run qed (no other tool): the
# formatting of the models, the grammars, the documents qed writes, the
# schemas, the architecture against its baseline, qed's own generated code.
# The `coverage` job runs them on the instrumented qed, so that the commands
# they call count as reached (step 65j); `verify` runs the same, one by one.
#
#   QED=target/debug/qed scripts/check-qed-gates.sh
set -euo pipefail
cd "$(dirname "$0")/.."
qed=${QED:-target/debug/qed}
"$qed" fmt --check --canonical model/domain/*.tuml model/self/*.tuml model/units/*.tuml model/lexicon/*.tuml model/kinds/*.tuml model/targets/*.tuml model/fixtures/*.tuml model/fixtures/transform/*.tuml model/transformations/*.tuml
for f in model/transformations/*.tuml; do "$qed" check "$f"; done
"$qed" parse model/domain/shop.tuml | diff - model/fixtures/shop.ir.json
for k in model patch target transformation model/grammar/alf.ebnf; do "$qed" grammar "$k" --check; done
for l in alf sql wit c system-verilog rust python; do
  "$qed" grammar "model/grammar/$l.print.ebnf" --check --metamodel "model/self/$l.tuml"
done
"$qed" rules --docs docs/reference/diagnostics.md --check
"$qed" commands --docs docs/guide/cli.md --check
"$qed" commands --docs integrations/instructions.md --check
"$qed" architecture --check --baseline --format markdown
"$qed" schema --dir docs/reference --check
"$qed" language --check
"$qed" agent-files --check
"$qed" language --format textmate | diff - editors/vscode/syntaxes/tuml.tmLanguage.json
"$qed" language --format editor | diff - editors/vscode/language-configuration.json
"$qed" gen self --check
echo "qed's own gates: all pass"
