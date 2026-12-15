"""Repair an SBCL embedded-core trailer after the ELF file grew.

save-lisp-and-die with :executable t appends the Lisp image after the
runtime and ends the file with a 16-byte trailer: the image's file
offset (8 bytes, little-endian) followed by CORE_MAGIC (8 bytes). At
startup the runtime (SBCL's coreparse.c) reads that offset and loads
the image from there.

patchelf --set-interpreter and --add-rpath grow the file in the middle,
moving image and trailer together, but the recorded offset keeps
pointing where the image used to be. The runtime then finds no image
and answers like a bare SBCL: nodecode --version printing "SBCL 2.6.8"
instead of its own version is how that was found.

Usage:

    fix-sbcl-core.py PRISTINE PATCHED

Rewrites the 8 offset bytes in PATCHED so the image is found again.
Does nothing when the image did not move. Exits nonzero when PATCHED
has no repairable trailer, so a change that breaks these assumptions
fails the build instead of shipping a binary that cannot start.
"""

import struct
import sys

TRAILER = struct.Struct("<QQ")  # (image file offset, CORE_MAGIC)
U64 = struct.Struct("<Q")


def trailer(path):
    """Return (offset, magic) from a file's last 16 bytes."""
    with open(path, "rb") as f:
        f.seek(-TRAILER.size, 2)
        return TRAILER.unpack(f.read(TRAILER.size))


def magic_at(path, offset):
    """Return the 8 bytes at offset, read as a little-endian u64."""
    with open(path, "rb") as f:
        f.seek(offset)
        return U64.unpack(f.read(U64.size))[0]


def fix(pristine, patched):
    """Rewrite the trailer of patched; return the new offset.

    None when the image never moved (nothing written).
    """
    offset, magic = trailer(pristine)
    if magic_at(pristine, offset) != magic:
        raise ValueError(f"{pristine}: no embedded core at {offset:#x}")

    stale, magic_now = trailer(patched)
    if magic_now != magic:
        raise ValueError(f"{patched}: trailer magic changed, refusing")

    if magic_at(patched, stale) == magic:
        return None  # the image did not move

    with open(patched, "rb") as f:
        size = f.seek(0, 2)
    with open(pristine, "rb") as f:
        growth = size - f.seek(0, 2)

    moved = stale + growth
    if magic_at(patched, moved) != magic:
        raise ValueError(
            f"{patched}: image neither at {stale:#x} nor {moved:#x}; "
            "not a simple file growth, refusing to guess"
        )

    with open(patched, "r+b") as f:
        f.seek(-TRAILER.size, 2)
        f.write(U64.pack(moved))
    return moved


def main(argv):
    if len(argv) != 3:
        print("usage: fix-sbcl-core.py PRISTINE PATCHED", file=sys.stderr)
        return 2
    try:
        moved = fix(argv[1], argv[2])
    except (OSError, ValueError) as exc:
        print(f"fix-sbcl-core: {exc}", file=sys.stderr)
        return 1
    if moved is None:
        print("fix-sbcl-core: image did not move, nothing to do")
    else:
        print(f"fix-sbcl-core: image offset -> {moved:#x}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
