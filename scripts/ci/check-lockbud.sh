#!/bin/bash
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1
script_directory="$(cd "$(dirname "$0")" && pwd)"
log="${LOCKBUD_LOG_PATH:-lockbud-analysis.log}"
# Collect all crates rather than stopping at the first reviewed dependency report.
# Nonzero tool/compiler exits always fail; successful output is checked separately.
if cargo lockbud -k deadlock -b -l tokio_util -- --locked > "$log" 2>&1; then
  :
else
  status=$?
  cat "$log" >&2
  printf 'Lockbud did not complete successfully (exit %s).\n' "$status" >&2
  exit "$status"
fi
if ! python3 "$script_directory/check-lockbud-reports.py" "$log"; then
  cat "$log" >&2
  exit 1
fi

# A successful compiler exit without analysis must never qualify the client.
for crate in types state_processing slashing_protection lighthouse_validator_store validator_client beacon_chain lighthouse; do
  if ! grep -Eq "LOCKBUD_ANALYZED crate=$crate instances=[1-9][0-9]*$" "$log"; then
    printf 'Missing nonzero Lockbud analysis completion for %s.\n' "$crate" >&2
    exit 1
  fi
done
