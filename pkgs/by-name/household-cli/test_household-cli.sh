#! @bash@/bin/bash
# Tests for household-letta, the bash wrapper. The wrapper is four lines
# that set HOME and exec letta, so the tests run the real built binary
# with HOUSEHOLD_CLI_LETTA pointed at a fake recorder that prints what it
# received — the same interception the python tests did, now as a shell.
set -u

WRAPPER="${WRAPPER:?WRAPPER is not set}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# Fake letta: record HOME and argv, then stop.
cat > "$TMP/fake-letta" <<'EOF'
#! /bin/sh
echo "HOME=$HOME"
printf 'ARG=%s\n' "$@"
exit 0
EOF
chmod +x "$TMP/fake-letta"

fail=0

# 1. Execs letta with the household home, args untouched.
out="$(HOUSEHOLD_CLI_LETTA="$TMP/fake-letta" \
       HOUSEHOLD_CLI_HOME=/persist/letta-household \
       "$WRAPPER" cron list --json)"
[ "$(echo "$out" | head -1)" = "HOME=/persist/letta-household" ] \
  || { echo "FAIL: home not set to the household root"; fail=1; }
[ "$(echo "$out" | sed -n 2p)" = "ARG=cron" ] \
  && [ "$(echo "$out" | sed -n 4p)" = "ARG=--json" ] \
  || { echo "FAIL: args did not pass through untouched"; fail=1; }

# 2. A missing baked default is a loud error, not silence.
if HOUSEHOLD_CLI_LETTA="" HOUSEHOLD_CLI_HOME="" "$WRAPPER" --x >/dev/null 2>&1
then echo "FAIL: empty config should be a loud error"; fail=1
fi

if [ "$fail" = 0 ]; then echo "household-cli tests: all passed"; else exit 1; fi
