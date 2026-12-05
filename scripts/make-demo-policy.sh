#!/usr/bin/env bash
# Writes config/demo-trust-policy.json: the demo issuer's key and the demo
# resolver's receipt key, both derived from seeds published in the source.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -q -p civic-proof-issuer -p civic-proof-resolver
python3 - <<'PY'
import json, subprocess
policy = json.loads(subprocess.check_output(["target/debug/civic-proof-issuer", "trust-policy"]))
policy["receipt_keys"] = [json.loads(subprocess.check_output(["target/debug/civic-proof-resolver", "receipt-key"]))]
open("config/demo-trust-policy.json", "w").write(json.dumps(policy, indent=2) + "\n")
print("wrote config/demo-trust-policy.json")
PY
