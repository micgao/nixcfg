"""Start the store-installed client with its pinned Node runtime."""

import os
from pathlib import Path
import sys


def main():
    out = Path(__file__).resolve().parent.parent
    app = out / 'libexec' / 'languid'
    node = (app / 'nix-node').resolve()
    args = sys.argv[1:]
    if Path(__file__).name == 'languid-acp':
        args.insert(0, 'acp')
    elif args and args[0] == 'update' and not {'--check', '--help', '-h'}.intersection(args[1:]):
        sys.exit('Languid is managed by Nix. Update the derivation instead.')
    path = os.environ.get('PATH')
    os.environ['PATH'] = f'{node.parent}{os.pathsep}{path}' if path else str(node.parent)
    os.environ['LANGUID_NO_UPDATE_CHECK'] = '1'
    os.execv(node, [str(node), str(app / 'src' / 'cli.ts'), *args])


if __name__ == '__main__':
    main()
