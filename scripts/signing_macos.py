"""Developer ID signing and notarization for release builds.

Off unless PLAIT_CODESIGN_IDENTITY is set: development and pull-request builds
stay ad-hoc signed, exactly as before. A release build sets:

  PLAIT_CODESIGN_IDENTITY   "Developer ID Application: <name> (<team>)"
  PLAIT_INSTALLER_IDENTITY  "Developer ID Installer: <name> (<team>)"
  PLAIT_NOTARY_KEY_PATH     App Store Connect API key (.p8)
  PLAIT_NOTARY_KEY_ID       its Key ID
  PLAIT_NOTARY_ISSUER       its Issuer ID

With an identity set, every other variable is required: a half-configured
release fails instead of shipping unsigned or un-notarized parts.
"""

import os
from pathlib import Path
import plistlib
import subprocess

ROOT = Path(__file__).resolve().parent.parent
ENTITLEMENTS = ROOT / "packaging/macos/entitlements"
MACHO_MAGIC = {b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"\xbe\xba\xfe\xca"}


def _env(name):
    value = os.environ.get(name, "").strip()
    if not value:
        raise SystemExit(f"{name} is required when PLAIT_CODESIGN_IDENTITY is set.")
    return value


def enabled():
    if not os.environ.get("PLAIT_CODESIGN_IDENTITY", "").strip():
        return False
    for name in ("PLAIT_INSTALLER_IDENTITY", "PLAIT_NOTARY_KEY_PATH", "PLAIT_NOTARY_KEY_ID", "PLAIT_NOTARY_ISSUER"):
        _env(name)
    return True


def policy():
    """The signing label recorded in release manifests."""
    return "developer-id-notarized" if enabled() else "unsigned-preview"


def is_macho(path):
    path = Path(path)
    if path.is_symlink() or not path.is_file():
        return False
    with path.open("rb") as file:
        return file.read(4) in MACHO_MAGIC


def sign_code(path, entitlements=None):
    """Ad-hoc without an identity; otherwise Developer ID, hardened runtime, secure timestamp."""
    if not enabled():
        subprocess.run(["codesign", "--force", "--sign", "-", "--timestamp=none", str(path)], check=True)
        return
    args = ["codesign", "--force", "--options", "runtime", "--timestamp",
            "--sign", _env("PLAIT_CODESIGN_IDENTITY")]
    if entitlements:
        args += ["--entitlements", str(ENTITLEMENTS / f"{entitlements}.plist")]
    subprocess.run([*args, str(path)], check=True)


def sign_tree(root, entitlements=None):
    """Sign every Mach-O file under root (native modules, helper binaries)."""
    if not enabled():
        return
    for path in sorted(Path(root).rglob("*")):
        if is_macho(path):
            sign_code(path, (entitlements or {}).get(path.relative_to(root).as_posix()))


def installer_args():
    """Extra pkgbuild/productbuild arguments that sign the installer."""
    if not enabled():
        return []
    return ["--sign", _env("PLAIT_INSTALLER_IDENTITY"), "--timestamp"]


def sign_image(image):
    if enabled():
        subprocess.run(["codesign", "--force", "--timestamp", "--sign", _env("PLAIT_CODESIGN_IDENTITY"), str(image)], check=True)


def notarize(path, staple=None):
    """Submit path to Apple's notary service, wait, and staple the ticket.

    staple names what receives the ticket when it differs from what was
    submitted (an app submitted as a zip). A rejection prints Apple's log.
    """
    if not enabled():
        return
    key = ["--key", _env("PLAIT_NOTARY_KEY_PATH"), "--key-id", _env("PLAIT_NOTARY_KEY_ID"),
           "--issuer", _env("PLAIT_NOTARY_ISSUER")]
    result = subprocess.run(["xcrun", "notarytool", "submit", str(path), *key, "--wait",
                             "--output-format", "plist"], check=True, capture_output=True)
    outcome = plistlib.loads(result.stdout)
    if outcome.get("status") != "Accepted":
        subprocess.run(["xcrun", "notarytool", "log", outcome.get("id", ""), *key])
        raise SystemExit(f"Notarization of {Path(path).name} returned {outcome.get('status')}.")
    subprocess.run(["xcrun", "stapler", "staple", str(staple or path)], check=True)
    subprocess.run(["xcrun", "stapler", "validate", str(staple or path)], check=True)
