#!/usr/bin/env bash
# The deployment files qed generates (Kubernetes manifests, container files)
# have no finding of a configuration scanner beyond the accepted ones
# (scripts/accepted-findings.tsv), and hold no secret. The scanner runs
# offline: nothing generated is sent anywhere.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/lib-tools.sh
qed=${QED:-target/debug/qed}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
has checkov "scan of the deployment files" || exit 0
skip=$({ accepted checkov deploy-k8s; accepted checkov container; } | paste -sd, -)
status=0
for model in model/domain/shop.tuml model/fixtures/parts.tuml model/domain/pump.tuml; do
  for profile in local cloud; do
    out=$work/$(basename "$model" .tuml)-$profile
    "$qed" gen "$profile" --model "$model" --out "$out" >/dev/null
    if checkov -d "$out" --framework kubernetes dockerfile secrets --skip-check "$skip" \
         --compact --quiet --skip-download > "$work/report" 2>&1; then
      echo "deployment files (checkov): $model ($profile)"
    else
      cat "$work/report"; echo "FAIL: $model ($profile)"; status=1
    fi
  done
done
# The scan sees what it should: a container run as root is a finding.
sed 's/runAsNonRoot: true/runAsNonRoot: false/; /runAsUser/d; s/readOnlyRootFilesystem: true/readOnlyRootFilesystem: false/' \
  "$work/shop-cloud/deploy-k8s/kubernetes.yaml" > "$work/weak.yaml"
if checkov -f "$work/weak.yaml" --framework kubernetes --skip-check "$skip" \
     --compact --quiet --skip-download >/dev/null 2>&1; then
  echo "FAIL: a weakened deployment has no finding"; status=1
fi
exit $status
