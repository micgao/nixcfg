import importlib.util
import pathlib
import unittest

spec = importlib.util.spec_from_file_location(
    "tern_login_probe",
    pathlib.Path(__file__).with_name("tern-login-probe.py"),
)
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)


class TargetTests(unittest.TestCase):
    def test_probe_goes_to_bash(self):
        argv = ["-l", "-i", "-c", "echo __tern_login_path__; printenv PATH"]
        self.assertEqual(probe.target(argv), probe.BASH)

    def test_env_dump_goes_to_bash(self):
        self.assertEqual(probe.target(["-l", "-i", "-c", "env"]), probe.BASH)
        self.assertEqual(probe.target(["-l", "-c", "printenv PATH"]),
                         probe.BASH)

    def test_everything_else_goes_to_nushell(self):
        self.assertEqual(probe.target(["-l", "-e", "source x.nu"]), probe.NU)
        self.assertEqual(probe.target([]), probe.NU)


if __name__ == "__main__":
    unittest.main()
