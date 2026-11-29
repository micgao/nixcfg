"""Ensure a Letta capability-token file exists.

Usage: letta-token TOKEN_FILE [--dir-mode OCTAL] [--file-mode OCTAL]
       [--alnum]

Creates the token's directory, mints a token from 32 random bytes when
the file is missing or empty (base64, padding stripped; --alnum keeps
only letters and digits), and sets the file mode. An existing non-empty
token is never replaced. Replaces the writeShellScript token minters
that letta.nix, letta-local.nix and succession-candidates.nix each
carried a copy of.
"""

import argparse
import base64
import os
import sys
import tempfile


def generate(alnum):
    text = base64.b64encode(os.urandom(32)).decode("ascii")
    if alnum:
        return "".join(c for c in text if c.isalnum())
    return text.replace("=", "").replace("\n", "")


def ensure_token(token_file, dir_mode, file_mode, alnum):
    directory = os.path.dirname(os.path.abspath(token_file))
    os.makedirs(directory, exist_ok=True)
    if dir_mode is not None:
        os.chmod(directory, dir_mode)
    if not (os.path.isfile(token_file)
            and os.path.getsize(token_file) > 0):
        fd, tmp = tempfile.mkstemp(dir=directory, prefix=".token.")
        try:
            os.write(fd, generate(alnum).encode("ascii"))
        finally:
            os.close(fd)
        os.replace(tmp, token_file)
    os.chmod(token_file, file_mode)


def main(argv=None):
    parser = argparse.ArgumentParser(prog="letta-token")
    parser.add_argument("token_file")
    parser.add_argument("--dir-mode", default=None,
                        help="octal mode for the token directory")
    parser.add_argument("--file-mode", default="600",
                        help="octal mode for the token file")
    parser.add_argument("--alnum", action="store_true",
                        help="letters and digits only (succession)")
    args = parser.parse_args(argv)
    dir_mode = int(args.dir_mode, 8) if args.dir_mode else None
    ensure_token(args.token_file, dir_mode, int(args.file_mode, 8),
                 args.alnum)
    return 0


if __name__ == "__main__":
    sys.exit(main())
