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


    def test_copy_guard_preserves_overlapping_and_uncertain_audio(self):
        import numpy as np
        from live import CopyGuard
        rng = np.random.default_rng(17)
        ref = rng.normal(0,0.07,56000).astype("float32")
        mic = ref * 0.45
        guard = CopyGuard()
        self.assertEqual(guard.decide(0,168000,mic,0),"wait")
        self.assertEqual(guard.decide(0,168000,mic,0.81),"decode")
        guard.remember(0,168000,ref,False)
        self.assertEqual(guard.decide(0,168000,mic,1),"decode")
        guard.remember(0,168000,ref,True)
        self.assertEqual(guard.decide(0,168000,mic,2),"skip")
        self.assertEqual(guard.decide(0,168000,np.roll(mic,4),3),"decode")
        mic[25000:25500] += 0.02
        self.assertEqual(guard.decide(0,168000,mic,4),"decode")
        self.assertEqual(guard.decide(0,168000,np.zeros_like(mic),5),"decode")


if __name__ == "__main__":
    unittest.main()
