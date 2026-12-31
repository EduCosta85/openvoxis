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

    def test_configured_speech_controls_reach_decoder(self):
        from unittest.mock import patch
        model = Mock()
        model.transcribe.return_value = ([SimpleNamespace(start=0, text="ok")], None)
        with patch.dict("os.environ", {"OPENVOXIS_NO_SPEECH": "45", "OPENVOXIS_MIN_SPEECH": "800",
                                       "OPENVOXIS_PREVIOUS_TEXT": "1", "OPENVOXIS_SILENCE": "600"}):
            transcript(model, [Path("system.wav")])
        options = model.transcribe.call_args.kwargs
        self.assertEqual(options["no_speech_threshold"], 0.45)
        self.assertTrue(options["condition_on_previous_text"])
        self.assertEqual(options["vad_parameters"], {"min_silence_duration_ms": 600, "min_speech_duration_ms": 800})

    def test_only_long_concurrent_echo_is_removed(self):
        from workers.transcription.transcribe import merge
        text = "please send the final proposal"
        result = list(merge([(0, "mic", "A", text), (0.4, "system", "B", text),
                             (4, "mic", "A", text), (0, "mic", "A", "yes")]))
        self.assertEqual(len(result), 3)
        self.assertTrue(any("B:" in line for line in result))

    def test_fixed_language_cannot_be_replaced_silently(self):
        from workers.transcription.transcribe import language_for
        model = Mock()
        model.model.is_multilingual = False
        with self.assertRaises(ValueError):
            language_for(model, None, "pt")

    def test_live_echo_can_be_revised_without_losing_microphone(self):
        from workers.transcription.live import preview
        text = "please send the final proposal"
        turns = {"a": [(4, "mic", text)], "b": [(4.2, "system", text)]}
        self.assertEqual(preview(turns), [(4.2, "system", text)])
        turns["b"] = [(4.2, "system", "please keep the final proposal")]
        self.assertEqual(len(preview(turns)), 2)
        turns["b"] = []
        self.assertEqual(preview(turns), turns["a"])

    def test_echo_can_be_disabled(self):
        from unittest.mock import patch
        from workers.transcription.live import preview
        text = "please send the final proposal"
        with patch.dict("os.environ", OPENVOXIS_ECHO="off"):
            self.assertEqual(len(preview({"a":[(0,"mic",text),(0,"system",text)]})),2)

    def test_decode_time_does_not_invent_voice_measurements(self):
        model = Mock()
        model.transcribe.return_value = ([SimpleNamespace(start=0, text="ok")], None)
        durations = {}
        transcript(model, [Path("mic.wav")], durations=durations)
        self.assertGreaterEqual(durations["decode"],0)
        self.assertNotIn("voices",durations)

    def test_revisions_keep_channel_for_echo_and_use_temporary_labels(self):
        from workers.transcription.live import identify, preview
        voices = Mock(new={"voice-new": []})
        voices.label.side_effect = ["voice-new","voice-known","voice-new"]
        revised = [(1,"mic","a"),(2,"mic","b"),(3,"mic","c")]
        turns = identify(voices,Path("mic.wav"),revised,[2,3,4],{})
        self.assertEqual([name for _,name,_ in preview({"mic":turns})],["#1","voice-known","#1"])
        self.assertEqual([source for _,source,_,_ in turns],["mic"]*3)

    def test_revisions_and_echo_preserve_track_identity(self):
        from workers.transcription.live import Snapshots
        snapshots = Snapshots()
        text = "we need to update this file"
        mic = [(1,"mic",text)]
        first = snapshots.update({"mic":mic})[0][0]
        visible = snapshots.update({"mic":mic,"system":[(1,"system",text)]})
        self.assertEqual(len(visible),1)
        self.assertNotEqual(first,visible[0][0])
        self.assertEqual(snapshots.update({"mic":[(1.2,"mic","revised","#1")],"system":[]})[0][0],first)
        self.assertNotEqual(snapshots.update({"mic":[(5,"mic","revised")]})[0][0],first)

    def test_short_continuations_use_the_aligned_speaker_window(self):
        model = Mock()
        model.transcribe.return_value = ([
            SimpleNamespace(start=0, end=5, text="Please update"),
            SimpleNamespace(start=5.05, end=5.9, text="the report."),
            SimpleNamespace(start=6, end=7, text="Yes."),
            SimpleNamespace(start=14, end=17, text="And the"),
            SimpleNamespace(start=19, end=20, text="timeline"),
        ], None)
        voices = Mock()
        voices.label.side_effect = ["A", "B", "A", "C"]
        result = transcript(model, [Path("mic.wav")], voices=voices)
        self.assertTrue(model.transcribe.call_args.kwargs["word_timestamps"])
        self.assertEqual(voices.label.call_args_list[0].args, (Path("mic.wav"),0,5.9))
        self.assertEqual(result.splitlines(), ["[00:00] A: Please update the report.",
                         "[00:06] B: Yes.", "[00:14] A: And the", "[00:19] C: timeline"])

    def test_live_worker_can_discover_a_second_track(self):
        import tempfile
        from unittest.mock import patch
        from workers.transcription.live import follow
        with tempfile.TemporaryDirectory() as tmp:
            mic, system = Path(tmp)/"mic.wav", Path(tmp)/"system.wav"
            mic.touch()
            done = Mock()
            done.is_set.side_effect = [False, False, True]
            done.wait.side_effect = lambda _: system.touch()
            read = []
            def window(path, start):
                read.append((path.stem, start))
                return 168000, object()
            model = Mock()
            model.transcribe.return_value = ([], None)
            with patch("workers.transcription.live.window", window), patch("builtins.print"):
                follow(model, [mic], "en", done)
            self.assertEqual(read, [("mic",0),("mic",0),("system",0)])
            self.assertEqual(model.transcribe.call_count,2)

class WordTiming(unittest.TestCase):
    def test_long_pause_inside_a_decoder_segment_keeps_original_clock(self):
        from workers.transcription.echo import split_pauses
        from unittest.mock import patch
        words = [SimpleNamespace(start=0.2, end=1, word=" First."),
                 SimpleNamespace(start=14, end=15, word=" Next"),
                 SimpleNamespace(start=15.1, end=16, word=" item!")]
        segment = SimpleNamespace(start=0.2, end=16, text=" First. Next item!", words=words)
        self.assertEqual(list(split_pauses([segment], 14000)), [segment])
        parts = list(split_pauses([segment], 2000))
        self.assertEqual([(p.start,p.end,p.text) for p in parts],[(0.2,1,"First."),(14,16,"Next item!")])
        from workers.transcription.transcribe import decode_parts
        model = Mock()
        model.transcribe.return_value = ([segment], None)
        with patch("workers.transcription.transcribe.audio_parts", return_value=[(None,300,400)]):
            timed=list(decode_parts(model,Path("mic.wav"),"en",None,True))
        self.assertEqual([p.start for p in timed],[300.2,314])

    def test_partial_or_invalid_alignment_cannot_drop_spoken_words(self):
        from workers.transcription.echo import split_pauses
        words = [SimpleNamespace(start=0,end=1,word="A"),SimpleNamespace(start=12,end=13,word=" C")]
        original = SimpleNamespace(start=0,end=13,text="A B C",words=words)
        self.assertEqual(list(split_pauses([original],2000)),[original])
        words[1].word=" B C"
        words[1].end=None
        self.assertEqual(list(split_pauses([original],2000)),[original])
