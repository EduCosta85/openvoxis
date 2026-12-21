from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import Mock

from workers.transcription.transcribe import transcript


class Transcription(unittest.TestCase):
    def test_tracks_are_merged_by_time(self):
        model = Mock()
        model.transcribe.side_effect = [
            ([SimpleNamespace(start=61, text=" segunda")], None),
            ([SimpleNamespace(start=1, text="first")], None),
        ]
        result = transcript(model, [Path("mic.wav"), Path("system.wav")])
        self.assertEqual(result, "[00:01] system: first\n[01:01] mic: segunda")

    def test_silence_never_replaces_previous_text(self):
        model = Mock()
        model.transcribe.return_value = ([], None)
        with self.assertRaises(ValueError):
            transcript(model, [Path("mic.wav")])
