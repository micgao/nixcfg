"""household-letta: the letta CLI against the household backend state.

Runs as the calling user — no re-exec: the household state at
/persist/letta-household is micgao-owned 0700, so no other user could read
it anyway — with HOME pointed at the household root, since the CLI finds
its local-backend state under $HOME/.letta.

Configuration arrives as HOUSEHOLD_CLI_* environment variables, set by
package.nix with --set-default (baked defaults, still overridable from the
environment, which is what the tests use to intercept the exec).
"""

import os
import sys


def main():
    env = os.environ
    letta = env["HOUSEHOLD_CLI_LETTA"]
    env["HOME"] = env["HOUSEHOLD_CLI_HOME"]
    os.execv(letta, [letta, *sys.argv[1:]])
    return 1  # unreachable: execv never returns on success


if __name__ == "__main__":
    sys.exit(main())
