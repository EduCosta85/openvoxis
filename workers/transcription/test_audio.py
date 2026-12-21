"""Run with the optional CPU extra. No model or network required."""
import tempfile
import unittest
import wave
from pathlib import Path

from faster_whisper.audio import decode_audio


class DecodeAudio(unittest.TestCase):
    def test_pcm_from_recorder(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "microfone.wav"
            with wave.open(str(path), "wb") as out:
                out.setparams((1, 2, 48000, 0, "NONE", "NONE"))
                out.writeframes(bytes(96000))
            samples = decode_audio(str(path), sampling_rate=16000)
            self.assertEqual(len(samples), 16000)


if __name__ == "__main__":
    unittest.main()
