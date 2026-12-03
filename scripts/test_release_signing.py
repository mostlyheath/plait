import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import signing_macos as signing

FULL = {
    "PLAIT_CODESIGN_IDENTITY": "Developer ID Application: Example (TEAMID1234)",
    "PLAIT_INSTALLER_IDENTITY": "Developer ID Installer: Example (TEAMID1234)",
    "PLAIT_NOTARY_KEY_PATH": "/tmp/AuthKey_X.p8",
    "PLAIT_NOTARY_KEY_ID": "X",
    "PLAIT_NOTARY_ISSUER": "issuer",
}


class SigningTests(unittest.TestCase):
    def test_off_by_default(self):
        with mock.patch.dict(os.environ, {}, clear=True):
            self.assertFalse(signing.enabled())
            self.assertEqual(signing.policy(), "unsigned-preview")
            self.assertEqual(signing.installer_args(), [])

    def test_half_configured_release_fails(self):
        env = dict(FULL)
        del env["PLAIT_NOTARY_ISSUER"]
        with mock.patch.dict(os.environ, env, clear=True):
            with self.assertRaises(SystemExit):
                signing.enabled()

    def test_full_configuration(self):
        with mock.patch.dict(os.environ, FULL, clear=True):
            self.assertTrue(signing.enabled())
            self.assertEqual(signing.policy(), "developer-id-notarized")
            self.assertEqual(signing.installer_args(),
                             ["--sign", FULL["PLAIT_INSTALLER_IDENTITY"], "--timestamp"])

    def test_signed_code_uses_hardened_runtime_and_entitlements(self):
        with mock.patch.dict(os.environ, FULL, clear=True), mock.patch("subprocess.run") as run:
            signing.sign_code("/tmp/node", "node")
            args = run.call_args.args[0]
            self.assertIn("--options", args)
            self.assertEqual(args[args.index("--options") + 1], "runtime")
            self.assertIn("--timestamp", args)
            self.assertTrue(args[args.index("--entitlements") + 1].endswith("entitlements/node.plist"))

    def test_macho_detection(self):
        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory) / "addon.node"
            binary.write_bytes(b"\xcf\xfa\xed\xfe" + b"\0" * 16)
            text = Path(directory) / "index.js"
            text.write_text("module.exports = 1\n")
            self.assertTrue(signing.is_macho(binary))
            self.assertFalse(signing.is_macho(text))

    def test_entitlement_files_exist(self):
        for name in ("app", "node"):
            self.assertTrue((signing.ENTITLEMENTS / f"{name}.plist").is_file())


if __name__ == "__main__":
    unittest.main()
