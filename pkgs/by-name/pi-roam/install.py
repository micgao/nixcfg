import json
import os
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path


def extract(archive, dest):
    dest.mkdir(parents=True, exist_ok=True)
    with tarfile.open(archive, 'r:gz') as tar:
        tar.extractall(dest, filter='fully_trusted')


def install(out):
    root = out / 'libexec' / 'pi-roam'
    build = os.environ['PI_ROAM_BUILD']
    node_name = os.environ['PI_ROAM_NODE_NAME']
    pi_env_version = os.environ['PI_ROAM_PI_ENV_VERSION']

    node_dir = root / 'node' / node_name
    extract(os.environ['PI_ROAM_NODE_SRC'], node_dir)
    node = node_dir / 'bin' / 'node'
    subprocess.run(
        [
            'patchelf',
            '--set-interpreter',
            os.environ['PI_ROAM_NODE_INTERPRETER'],
            '--set-rpath',
            f"$ORIGIN/../lib:{os.environ['PI_ROAM_NODE_RPATH']}",
            str(node),
        ],
        check=True,
    )

    pi_env_dir = root / 'pi-env' / pi_env_version
    for archive in json.loads(os.environ['PI_ROAM_PI_ENV_SRCS']).values():
        extract(archive, pi_env_dir)

    build_dir = root / 'pi-roam' / build
    extract(os.environ['PI_ROAM_SRC'], build_dir)
    (build_dir / 'node').symlink_to(f'../../node/{node_name}')
    (build_dir / 'pi-env').symlink_to(f'../../pi-env/{pi_env_version}')

    bin_dir = out / 'bin'
    bin_dir.mkdir(parents=True)
    (bin_dir / 'pi-roam').symlink_to(
        f'../libexec/pi-roam/pi-roam/{build}/bin/pi-roam'
    )


def check(out):
    root = out / 'libexec' / 'pi-roam'
    build = os.environ['PI_ROAM_BUILD']
    node_name = os.environ['PI_ROAM_NODE_NAME']
    pi_env_version = os.environ['PI_ROAM_PI_ENV_VERSION']
    build_dir = root / 'pi-roam' / build

    with tempfile.TemporaryDirectory() as home:
        env = dict(os.environ)
        env.update(
            {
                'HOME': home,
                'XDG_CONFIG_HOME': f'{home}/config',
                'XDG_DATA_HOME': f'{home}/data',
                'XDG_STATE_HOME': f'{home}/state',
                'XDG_CACHE_HOME': f'{home}/cache',
            }
        )

        def run(args):
            return subprocess.check_output(args, env=env, text=True, cwd=home)

        node_version = run([str(root / 'node' / node_name / 'bin' / 'node'), '--version'])
        assert node_version.strip() == os.environ['PI_ROAM_NODE_VERSION'], node_version

        esbuild = build_dir / 'node_modules' / '@esbuild' / 'linux-x64' / 'bin' / 'esbuild'
        esbuild_version = run([str(esbuild), '--version'])
        assert esbuild_version.strip() == os.environ['PI_ROAM_ESBUILD_VERSION'], esbuild_version

        pi_env = root / 'pi-env' / pi_env_version / 'pi-env-linux-x64' / 'pi-env'
        pi_env_version_output = run([str(pi_env), '--version'])
        assert pi_env_version_output.strip() == f'pi-env {pi_env_version}', pi_env_version_output

        version = run([str(out / 'bin' / 'pi-roam'), '--version'])
        assert version.strip() == os.environ['PI_ROAM_VERSION'], version


if __name__ == '__main__':
    out = Path(os.environ['out'])
    if len(sys.argv) > 1 and sys.argv[1] == '--check':
        check(out)
    else:
        install(out)
