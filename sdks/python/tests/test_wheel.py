import platform
import sys
import unittest
from email import message_from_string
from importlib.metadata import distribution


class WheelTests(unittest.TestCase):
    @unittest.skipUnless(sys.platform == "darwin", "macOS wheel tags")
    def test_macos_tag_matches_the_installed_architecture(self):
        # Installing each wheel in isolation succeeds even if both claim to be universal.
        metadata = message_from_string(distribution("piqit").read_text("WHEEL"))
        tags = metadata.get_all("Tag", [])
        self.assertEqual(len(tags), 1)
        self.assertRegex(tags[0], rf"^py3-none-macosx_\d+_\d+_{platform.machine()}$")
