"""Run with the optional CPU extra. No model or network required."""
import tempfile
import unittest
import wave
from pathlib import Path

from faster_whisper.audio import decode_audio
from unittest.mock import Mock, patch
from transcribe import language_for, audio_parts, decode_parts


class DecodeAudio(unittest.TestCase):
    def test_vote_samples_no_more_than_twelve_windows_per_track(self):
        import contextlib
        import numpy as np
        class Pcm:
            def __init__(self, silent):
                self.silent=silent
                self.starts=[]
                self.chunk=np.full(30*48000, 800, dtype="<i2").tobytes()
            def pcm(self):return contextlib.nullcontext(self)
            def getnchannels(self):return 1
            def getsampwidth(self):return 2
            def getframerate(self):return 48000
            def getnframes(self):return 3600*48000
            def setpos(self, start):self.starts.append(start)
            def readframes(self, size):
                return bytes(size*2) if self.silent and len(self.starts)==1 else self.chunk
        mic,system=Pcm(True),Pcm(False)
        model=Mock()
        model.detect_language.side_effect=([("en",0.49,None)]*9 + [("pt",0.5,None)]*2
                                           + [("pt",0.55,None)]*7 + [("en",0.95,None)]*5)
        self.assertEqual(language_for(model,mic,None),"pt")
        self.assertEqual(language_for(model,system,None),"en")
        self.assertEqual(model.detect_language.call_count,23)
        for path in (mic,system):
            self.assertEqual(len(path.starts),12)
            self.assertEqual(path.starts[0],0)
            self.assertEqual(path.starts[-1],path.getnframes()-30*48000)

    def test_compact_import_nested_voice_sample_and_cleanup(self):
        import av
        import numpy as np
        from transcribe import prepared_track
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "system.m4a"
            with av.open(str(path), "w", format="mp4") as container:
                audio = container.add_stream("aac", rate=48000)
                audio.layout = "mono"
                values = (np.sin(np.arange(48000*4)*0.05)*10000).astype("int16")
                frame = av.AudioFrame.from_ndarray(values.reshape(1,-1), format="s16", layout="mono")
                frame.sample_rate = 48000
                for packet in audio.encode(frame) + audio.encode(None):
                    container.mux(packet)
            original = path.read_bytes()
            with prepared_track(path) as track:
                self.assertEqual(track.stem, "system")
                with track.pcm() as reader:
                    reader.readframes(48000)
                    with track.pcm() as sample:
                        sample.setpos(48000)
                        expected = sample.readframes(4800)
                    self.assertEqual(reader.readframes(4800), expected)
                model = Mock()
                model.detect_language.return_value = ("pt", 0.98, [])
                self.assertEqual(language_for(model, track, None), "pt")
                self.assertGreaterEqual(next(audio_parts(track))[2], 3.99)
            self.assertTrue(track.stream.closed)
            self.assertEqual(path.read_bytes(), original)
            self.assertEqual(list(Path(tmp).iterdir()), [path])


    def test_preview_excludes_long_silence_and_clipped_audio(self):
        import numpy as np
        import runpy
        preview = runpy.run_path(str(Path(__file__).resolve().parents[1] / "speakers/identify.py"))["preview_interval"]
        audio = np.zeros(48000 * 8, dtype=np.float32)
        self.assertIsNone(preview(audio, np))
        audio[:96000] = 1
        self.assertIsNone(preview(audio, np))
        audio[144000:336000] = 0.2
        self.assertEqual(preview(audio, np), (3.0, 4.0))

    def test_parts_cover_every_frame_and_cut_inside_silence(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "long.wav"
            pcm = b"\x00\x20" * (48000 * 3) + bytes(48000) + b"\x00\x10" * (48000 * 6)
            with wave.open(str(path), "wb") as out:
                out.setparams((1, 2, 48000, 0, "NONE", "NONE"))
                out.writeframes(pcm)
            import numpy as np
            expected = decode_audio(str(path), sampling_rate=16000)
            offset = 0
            offsets = []
            addresses = set()
            for buf, at, duration in audio_parts(path, seconds=5):
                self.assertEqual(duration, 9.5)
                self.assertAlmostEqual(at, offset / 16000)
                offsets.append(at)
                addresses.add(buf.ctypes.data)
                self.assertLessEqual(len(buf), 5 * 16000)
                np.testing.assert_array_equal(buf, expected[offset:offset + len(buf)])
                offset += len(buf)
            self.assertEqual(offset, len(expected))
            self.assertEqual(len(addresses), 1)
            self.assertTrue(3 < offsets[1] < 3.5)
            path.write_bytes(path.read_bytes()[:-48000])
            with self.assertRaisesRegex(ValueError, "Truncated"):
                list(audio_parts(path, seconds=4))

    def test_absolute_voice_intervals_after_partition(self):
        from types import SimpleNamespace
        segment = SimpleNamespace(start=0.25, end=1.5, text="Test")
        model = Mock()
        model.transcribe.return_value = ([segment], None)
        with patch("transcribe.audio_parts", return_value=[("a", 0, 480), ("b", 298.5, 480)]):
            turns = list(decode_parts(model, Path("mic.wav"), "pt", True, True))
        self.assertEqual([(t.start, t.end) for t in turns], [(0.25, 1.5), (298.75, 300)])

    def test_pcm_from_recorder(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "microfone.wav"
            with wave.open(str(path), "wb") as out:
                out.setparams((1, 2, 48000, 0, "NONE", "NONE"))
                out.writeframes(bytes(96000))
            samples = decode_audio(str(path), sampling_rate=16000)
            self.assertEqual(len(samples), 16000)


    def test_speech_between_silent_samples_uses_remaining_votes(self):
        import contextlib
        class Sparse:
            stem = "mic"
            def pcm(self): return contextlib.nullcontext(self)
            def getnchannels(self): return 1
            def getsampwidth(self): return 2
            def getframerate(self): return 48000
            def getnframes(self): return 25 * 30 * 48000
            def setpos(self, start): self.start = start
            def readframes(self, size):
                if self.start == 30 * 48000:
                    return b"\x00\x10" * size
                return bytes(2 * size)
        model = Mock()
        model.detect_language.return_value = ("en", 0.83, [])
        with patch("faster_whisper.vad.get_speech_timestamps",return_value=[{}]):
            self.assertEqual(language_for(model, Sparse(), None), "en")
        self.assertEqual(model.detect_language.call_count, 1)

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
