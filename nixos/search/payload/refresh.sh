#!/usr/bin/env bash
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)" || exit 1
index_root="${QMD_INDEX_ROOT:-/persist/letta-household/.letta/lc-local-backend/memfs/agent-local-6e7b9ce6-880b-44ef-81cd-4a08c93fdf6d}"
cd -P -- "$index_root" || exit 1

# QMD walks up to a parent project or falls back to the user's global index.
if [[ ! -f .qmd/index.yml && ! -f .qmd/index.yaml ]]; then
  echo "qmd-history-refresh: missing project config in $PWD/.qmd" >&2
  exit 1
fi
if ! index_path="$(qmd status | sed -n 's/^Index: *//p')" || [[ "$index_path" != "$PWD/.qmd/index.sqlite" ]]; then
  echo "qmd-history-refresh: expected $PWD/.qmd/index.sqlite, got '${index_path}'" >&2
  exit 1
fi

# A failed source can still leave other transcripts ready to index.
status=0
python3 "$here/letta-history-export.py" --config "$here/history-sources.json" || status=1
qmd update || status=$?
qmd embed || status=$?
exit "$status"
