import subprocess
import tempfile
import unittest
from pathlib import Path

import changelog


def run(root, *args):
    subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True)


def repo():
    """A Git repository with an empty changes/ folder and its README."""
    root = Path(tempfile.mkdtemp())
    run(root, "init", "-q", "-b", "main")
    run(root, "config", "user.email", "test@example.com")
    run(root, "config", "user.name", "Test")
    (root / "changes").mkdir()
    (root / "changes" / "README.md").write_text("How to write a note.\n")
    commit(root, "start")
    return root


def commit(root, message, notes=None):
    for name, body in (notes or {}).items():
        path = root / "changes" / name
        if body is None:
            path.unlink()
        else:
            path.write_text(body)
    run(root, "add", "-A")
    run(root, "commit", "-q", "--allow-empty", "-m", message)


class Notes(unittest.TestCase):
    def test_notes_since_the_previous_tag_are_grouped_by_category(self):
        root = repo()
        commit(root, "shipped", {"old.md": "Fixed\nAlready released.\n"})
        run(root, "tag", "v0.1.0-preview.81")
        commit(root, "b", {"b.md": "Fixed\nThreads keep their name.\n"})
        commit(root, "a", {"a.md": "Added\nCreate Linear issues\nfrom Plait.\n"})
        text = changelog.notes("v0.1.0-preview.82", "v0.1.0-preview.81", root)
        self.assertEqual(
            text,
            "### Added\n\n- Create Linear issues from Plait.\n\n### Fixed\n\n- Threads keep their name.",
        )
        self.assertNotIn("Already released", text)

    def test_a_shipped_note_edited_later_does_not_ship_again(self):
        root = repo()
        commit(root, "shipped", {"old.md": "Fixed\nOld.\n"})
        run(root, "tag", "v0.1.0-preview.81")
        commit(root, "edit", {"old.md": "Fixed\nOld, reworded.\n", "new.md": "Changed\nNew.\n"})
        self.assertEqual(changelog.notes("v0.1.0-preview.82", "v0.1.0-preview.81", root), "### Changed\n\n- New.")

    def test_a_note_removed_before_release_is_left_out(self):
        root = repo()
        run(root, "tag", "v0.1.0-preview.81")
        commit(root, "add", {"gone.md": "Fixed\nReverted.\n", "kept.md": "Fixed\nKept.\n"})
        commit(root, "revert", {"gone.md": None})
        self.assertEqual(changelog.notes("v0.1.0-preview.82", "v0.1.0-preview.81", root), "### Fixed\n\n- Kept.")

    def test_the_first_release_takes_every_note(self):
        root = repo()
        commit(root, "a", {"a.md": "Added\nFirst.\n"})
        self.assertEqual(changelog.notes("v0.1.0-preview.1", "", root), "### Added\n\n- First.")

    def test_a_preview_without_new_notes_is_refused(self):
        root = repo()
        commit(root, "shipped", {"old.md": "Fixed\nOld.\n"})
        run(root, "tag", "v0.1.0-preview.81")
        with self.assertRaisesRegex(changelog.Invalid, "no change notes"):
            changelog.notes("v0.1.0-preview.82", "v0.1.0-preview.81", root)

    def test_a_final_without_new_notes_promotes_the_preview(self):
        root = repo()
        run(root, "tag", "v0.1.0-preview.92")
        self.assertEqual(
            changelog.notes("v0.1.0", "v0.1.0-preview.92", root),
            "Everything in v0.1.0-preview.92, now as the release.",
        )

    def test_bad_notes_tags_and_missing_previous_tags_are_refused(self):
        root = repo()
        run(root, "tag", "v0.1.0-preview.81")
        for body in ("Improved\nSomething.\n", "Fixed\n"):
            commit(root, "bad", {"bad.md": body})
            with self.subTest(body=body), self.assertRaises(changelog.Invalid):
                changelog.notes("v0.1.0-preview.82", "v0.1.0-preview.81", root)
        commit(root, "good", {"bad.md": "Fixed\nGood.\n"})
        with self.assertRaises(changelog.Invalid):
            changelog.notes("preview-82", "v0.1.0-preview.81", root)
        with self.assertRaisesRegex(changelog.Invalid, "fetch tags"):
            changelog.notes("v0.1.0-preview.82", "v0.1.0-preview.80", root)


class Check(unittest.TestCase):
    def test_every_note_is_validated(self):
        root = repo()
        commit(root, "a", {"a.md": "Fixed\nFine.\n"})
        self.assertEqual(changelog.check(root), 1)
        commit(root, "b", {"b.md": "Improved\nNot a category.\n"})
        with self.assertRaises(changelog.Invalid):
            changelog.check(root)


if __name__ == "__main__":
    unittest.main()
