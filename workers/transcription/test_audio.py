"""Run with the optional CPU extra. No model or network required."""
import tempfile
import unittest
import wave
from pathlib import Path

from faster_whisper.audio import decode_audio
from unittest.mock import Mock, patch
from transcribe import language_for


class DecodeAudio(unittest.TestCase):
    def test_pcm_from_recorder(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "microfone.wav"
            with wave.open(str(path), "wb") as out:
                out.setparams((1, 2, 48000, 0, "NONE", "NONE"))
                out.writeframes(bytes(96000))
            samples = decode_audio(str(path), sampling_rate=16000)
            self.assertEqual(len(samples), 16000)


    def test_unknown_speech_is_distinct_from_an_empty_track(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "system.wav"
            model = Mock()
            model.detect_language.return_value = ("pt", 0.49, [])
            with wave.open(str(path), "wb") as out:
                out.setparams((1, 2, 48000, 0, "NONE", "NONE"))
                out.writeframes(bytes(96000 * 30))
                out.writeframes(b"\x00\x10" * 48000)
            with patch("faster_whisper.vad.get_speech_timestamps", return_value=[{}]):
                with self.assertRaisesRegex(ValueError, "Uncertain language"):
                    language_for(model, path, None)
            model.detect_language.return_value = ("pt", 0.50, [])
            self.assertEqual(language_for(model, path, None), "pt")
            model.detect_language.return_value = ("pt", 0.2, [])
            with patch("faster_whisper.vad.get_speech_timestamps", return_value=[]):
                self.assertIsNone(language_for(model, path, None))


if __name__ == "__main__":
    unittest.main()
