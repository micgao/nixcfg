"""Login-shell shim for Tern's environment probe.

Tern learns the login environment by running a probe through the
login shell (observed on 0.9.42, from this shim's own log):

    $SHELL -l -i -c "printf '__stencil_login_env__\n'; \
        /usr/bin/env -0; printf '__stencil_login_env__\n'"

It takes the program from $SHELL, so a nushell user is asked to
answer a POSIX probe. Nushell cannot: it prints only the final
pipeline's value, the leading marker never appears, the reader
times out, and Tern falls back to the libc default PATH -- panes
and spawned agents lose the profile directories.

Installed as bin/nu and pointed at by SHELL inside Tern's wrapper:
probe invocations are handed to bash, everything else to nushell,
with the argument list unchanged either way.
"""

import os
import sys

MARKER = "__stencil_login_env__"
BASH = os.environ.get("TERN_PROBE_BASH", "/bin/bash")
NU = os.environ.get("TERN_PROBE_NU", "/bin/nu")


def target(argv):
    # Capture probes are one-shot -c invocations (the 0.5.x marker
    # protocol, or 0.9.x's env dump); pane launches are -l -e and
    # never use -c. Any -c call gets POSIX semantics from bash.
    if "-c" in argv or any(MARKER in arg for arg in argv):
        return BASH
    return NU


def main():
    program = target(sys.argv[1:])
    os.execv(program, [program] + sys.argv[1:])


if __name__ == "__main__":
    main()
