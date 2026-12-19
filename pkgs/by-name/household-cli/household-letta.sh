#! @bash@/bin/bash
# household-letta: the letta CLI against the household backend state.
# Replaces the old python wrapper (same behavior, no interpreter dep):
# runs as the calling user — no re-exec, the household state at
# /persist/letta-household is micgao-owned 0700 — with HOME pointed at
# the household root, since the CLI finds its local-backend state under
# $HOME/.letta. Configuration arrives as HOUSEHOLD_CLI_* environment
# variables, baked by package.nix with makeWrapper --set-default
# (overridable from the environment, which is what the tests use).
set -eu

export HOME="${HOUSEHOLD_CLI_HOME:?HOUSEHOLD_CLI_HOME is not set}"
exec "${HOUSEHOLD_CLI_LETTA:?HOUSEHOLD_CLI_LETTA is not set}" "$@"
