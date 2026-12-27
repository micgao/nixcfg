"""Export Letta transcripts and refresh the seat's QMD history index.

Verifies the seat's QMD database before exporting or indexing because QMD
can otherwise select a parent project or the user's global index.
QMD_INDEX_ROOT selects the project root containing .qmd/index.yml or
.qmd/index.yaml.
"""

import os
import re
import subprocess
import sys
from pathlib import Path

DEFAULT_INDEX_ROOT = (
    "/persist/letta-household/.letta/lc-local-backend/memfs/"
    "agent-local-6e7b9ce6-880b-44ef-81cd-4a08c93fdf6d"
)


def main() -> int:
    root = Path(
        os.environ.get("QMD_INDEX_ROOT") or DEFAULT_INDEX_ROOT
    ).resolve()
    try:
        os.chdir(root)
    except OSError as exc:
        print(
            f"qmd-history-refresh: cannot enter {root}: {exc}",
            file=sys.stderr,
        )
        return 1

    qmd_dir = root / ".qmd"
    if not any(
        (qmd_dir / name).is_file() for name in ("index.yml", "index.yaml")
    ):
        print(
            f"qmd-history-refresh: missing project config in {qmd_dir}",
            file=sys.stderr,
        )
        return 1

    expected = str(qmd_dir / "index.sqlite")
    status = subprocess.run(
        ["qmd", "status"], capture_output=True, text=True
    )
    match = re.search(r"^Index: *(.*)$", status.stdout, re.M)
    index_path = (match.group(1) if match else "").strip()
    if index_path != expected:
        print(
            f"qmd-history-refresh: expected {expected}, got '{index_path}'",
            file=sys.stderr,
        )
        return 1

    export = os.environ.get("QMD_HISTORY_EXPORT")
    sources = os.environ.get("QMD_HISTORY_SOURCES")
    if not export or not sources:
        print(
            "qmd-history-refresh: QMD_HISTORY_EXPORT and "
            "QMD_HISTORY_SOURCES must be set",
            file=sys.stderr,
        )
        return 1

    code = 0
    if subprocess.run(
        [sys.executable, export, "--config", sources]
    ).returncode != 0:
        code = 1
    for args in (["qmd", "update"], ["qmd", "embed"]):
        rc = subprocess.run(args).returncode
        if rc != 0:
            code = rc
    return code


if __name__ == "__main__":
    sys.exit(main())
