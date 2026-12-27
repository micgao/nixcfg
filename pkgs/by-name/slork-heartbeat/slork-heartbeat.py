"""Slork's heartbeat knock: strip the prompt's YAML frontmatter, then hand the
rest to slork-talk on stdin.

The awk this replaces was `c<2 { if ($0=="---") c++; next } 1`: every line up
to and including the second line that is exactly `---` is dropped; if fewer
than two exist, nothing is passed on.
"""

import subprocess
import sys


def strip_frontmatter(raw: bytes) -> bytes:
    lines = raw.split(b"\n")
    if lines and lines[-1] == b"":
        lines.pop()
    kept = []
    seen = 0
    for line in lines:
        if seen < 2:
            if line == b"---":
                seen += 1
            continue
        kept.append(line)
    return b"".join(line + b"\n" for line in kept)


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: slork-heartbeat PROMPT_FILE", file=sys.stderr)
        return 2
    with open(sys.argv[1], "rb") as handle:
        prompt = strip_frontmatter(handle.read())
    return subprocess.run(["slork-talk"], input=prompt).returncode


if __name__ == "__main__":
    sys.exit(main())
