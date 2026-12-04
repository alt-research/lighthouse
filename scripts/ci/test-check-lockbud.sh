#!/usr/bin/env bash
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1
subject="$(cd "$(dirname "$0")" && pwd)/check-lockbud.sh"
temporary="$(mktemp -d)"
trap 'rm -rf "$temporary"' EXIT
mkdir "$temporary/bin"
cat > "$temporary/bin/cargo" <<'CARGO'
#!/usr/bin/env bash
case "$LOCKBUD_TEST_CASE" in
  failed) echo 'compiler could not run'; exit 17 ;;
  finding) echo '{"bug_kind":"DoubleLock"}'; exit 0 ;;
  large) echo '{"bug_kind":"DoubleLock"}'; head -c 200000 /dev/zero | tr '\0' x; exit 0 ;;
  clean) for crate in types state_processing slashing_protection lighthouse_validator_store validator_client beacon_chain lighthouse; do echo "LOCKBUD_ANALYZED crate=$crate instances=1"; done; exit 0 ;;
  inert) echo 'compiler completed without analyzing'; exit 0 ;;
esac
CARGO
chmod +x "$temporary/bin/cargo"
for scenario in failed finding large inert clean; do
  if PATH="$temporary/bin:$PATH" LOCKBUD_TEST_CASE="$scenario" LOCKBUD_LOG_PATH="$temporary/analysis-$scenario.log" bash "$subject" > "$temporary/$scenario.log" 2>&1; then
    result=0
  else
    result=$?
  fi
  if [[ "$scenario" == clean ]]; then
    [[ "$result" == 0 ]] || { cat "$temporary/$scenario.log"; exit 1; }
  else
    [[ "$result" != 0 ]] || { echo "Incorrect success for $scenario"; cat "$temporary/$scenario.log"; exit 1; }
  fi
done
python3 "$(dirname "$subject")/test-check-lockbud-reports.py"
echo 'Lockbud command failures, findings and successful analysis are distinguished.'
