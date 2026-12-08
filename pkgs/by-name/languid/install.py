import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def install(out, launcher):
    app = out / 'libexec' / 'languid'
    bin_dir = out / 'bin'
    bin_dir.mkdir(parents=True)
    shutil.copytree(Path.cwd(), app, symlinks=True)
    (app / 'nix-node').symlink_to(os.environ['LANGUID_NODE'])
    pi_workspace = app / 'packages' / 'pi-languid' / 'node_modules'
    pi_package = pi_workspace / '@earendil-works' / 'pi-coding-agent'
    pi_manifest = json.loads((pi_package / 'package.json').read_text())
    pi_shim = pi_workspace / '.bin' / 'pi'
    pi_shim.unlink()
    pi_shim.symlink_to(os.path.relpath(pi_package / pi_manifest['bin']['pi'], pi_shim.parent))
    metadata = {
        'version': os.environ['LANGUID_PACKAGE_VERSION'],
        'revision': os.environ['LANGUID_PACKAGE_REVISION'],
        'sha256': os.environ['LANGUID_PACKAGE_SHA256'],
        'service': 'https://languid.ai',
        'binDir': str(bin_dir),
    }
    (app / 'client-install.json').write_text(json.dumps(metadata) + '\n')
    executable = bin_dir / 'languid'
    executable.write_text(f'#!{os.environ["LANGUID_PYTHON"]}\n' + launcher.read_text())
    executable.chmod(0o755)
    (bin_dir / 'marshell').symlink_to('languid')


def check(out):
    app = out / 'libexec' / 'languid'
    executable = out / 'bin' / 'languid'
    pi = app / 'packages' / 'pi-languid' / 'node_modules' / '.bin' / 'pi'
    with tempfile.TemporaryDirectory() as home:
        env = {'HOME': home, 'PATH': '', 'PI_SKIP_VERSION_CHECK': '1'}
        version = subprocess.check_output([executable, '--version'], env=env, text=True)
        assert version.startswith(f'languid {os.environ["LANGUID_PACKAGE_VERSION"]} (')
        subprocess.check_output([executable, '--help'], env=env)
        whoami = subprocess.run([executable, 'whoami'], env=env, capture_output=True, text=True)
        assert whoami.returncode == 1 and 'not signed in' in whoami.stderr, whoami.stderr
        update = subprocess.run([executable, 'update'], env=env, capture_output=True, text=True)
        assert update.returncode == 1 and 'managed by Nix' in update.stderr
        env['PATH'] = str(Path(os.environ['LANGUID_NODE']).parent)
        subprocess.run([pi, '--version'], env=env, check=True)


if __name__ == '__main__':
    out = Path(os.environ['out'])
    if sys.argv[1] == '--check':
        check(out)
    else:
        install(out, Path(sys.argv[1]))
