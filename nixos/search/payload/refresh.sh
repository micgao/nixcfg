#!/usr/bin/env bash
# Re-export Letta conversation history to Markdown and refresh the QMD index.
# Run by the letta-history-index systemd user timer; safe to run by hand.
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
status=0
export_err="$(mktemp)"
trap 'rm -f "$export_err"' EXIT

# The systemd service has python3 on PATH; an interactive NixOS shell does not.
# Without this, running the script by hand skipped the export silently while the
# qmd update still ran — the index looked fresh because only vectors moved.
export_cmd=(python3 "$here/letta-history-export.py" --config "$here/history-sources.json")
if ! command -v python3 >/dev/null 2>&1 && command -v nix >/dev/null 2>&1; then
  export_cmd=(nix shell nixpkgs#python3 --command "${export_cmd[@]}")
fi

# A failing source (e.g. letta not reachable) still lets the others export.
if ! "${export_cmd[@]}" 2>"$export_err"; then
  status=1
  echo "refresh.sh: history export FAILED:" >&2
  cat "$export_err" >&2
else
  # Keep the per-source summary, drop nix's own chatter.
  grep '^\[' "$export_err" >&2 || true
fi

# qmd is installed under Michael's profile, not the system PATH this script gets,
# and `set -uo pipefail` (no -e) let both calls fail silently: the export moved, the
# vectors didn't, and `qmd status` still said "updated". The profile path is the one
# that works by hand; `nix path-info` is the fallback when the profile moves.
qmd_cmd=qmd
if ! command -v qmd >/dev/null 2>&1; then
  if [ -x /etc/profiles/per-user/micgao/bin/qmd ]; then
    qmd_cmd=/etc/profiles/per-user/micgao/bin/qmd
  elif resolved="$(nix path-info nixpkgs#qmd 2>/dev/null)"; then
    qmd_cmd="$resolved/bin/qmd"
  else
    echo "refresh.sh: qmd not found (profile or nix) — index left STALE" >&2
    exit 1
  fi
fi

# The writer must land on the index the reader reads. The memfs_search mod runs
# qmd with cwd=MEMORY_DIR, which walks up from there and finds the seat's local
# .qmd, shadowing the shared default. This service has no working directory of
# its own (systemd starts it at /), so without an explicit cd the update/embed
# calls resolve the shared default instead — the local index freezes while
# `qmd status` from home keeps looking healthy. The unit sets WorkingDirectory
# to the seat's memfs checkout root; the script cds there too (hand-runs from
# anywhere agree with the timer) and asserts the Index: line, so a wrong-store
# refresh fails loudly instead of silently. Found by Slork, 2026-12-02.
index_root="${QMD_INDEX_ROOT:-/persist/letta-household/.letta/lc-local-backend/memfs/agent-local-6e7b9ce6-880b-44ef-81cd-4a08c93fdf6d}"
if ! cd "$index_root" 2>/dev/null; then
  echo "refresh.sh: cannot cd to $index_root — index left STALE" >&2
  exit 1
fi

"$qmd_cmd" update || status=$?
# Only new or changed day files need vectors; otherwise this is a no-op.
"$qmd_cmd" embed || status=$?

# A count moving in the wrong sqlite is a refresh that did nothing useful:
# establish which store was fed before trusting the run (Slork's rule).
index_line="$("$qmd_cmd" status 2>/dev/null | sed -n 's/^Index: *//p')"
case "$index_line" in
  */.qmd/index.sqlite) ;;
  "") echo "refresh.sh: could not read Index: line — WHICH STORE WAS FED IS UNKNOWN" >&2; status=1 ;;
  *) echo "refresh.sh: wrong store fed: '$index_line' (expected a seat-local .qmd/index.sqlite)" >&2; status=1 ;;
esac

exit "$status"
