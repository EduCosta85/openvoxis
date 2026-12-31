"""Offline, explicitly selected faster-whisper model. No automatic downloads."""
from pathlib import Path
import sys
import json
import wave
from contextlib import contextmanager
from time import perf_counter
from collections import Counter
import os


def progress(stage, track="", position=0, total=0):
    if os.getenv("OPENVOXIS_PROGRESS") == "1":
        print("OV_PROGRESS " + json.dumps(dict(stage=stage, track=track, position=int(position),
                                                  total=int(total))), file=sys.stderr, flush=True)


class ImportedAudio:
    def __init__(self, path, stream):
        self.path, self.stream, self.stem = path, stream, path.stem

    def __str__(self):
        return str(self.path)

    @contextmanager
    def pcm(self):
        # Speaker sampling can be nested inside a suspended transcription iterator.
        position = self.stream.tell()
        try:
            self.stream.seek(0)
            with wave.open(self.stream, "rb") as reader:
                yield reader
        finally:
            self.stream.seek(position)


@contextmanager
def prepared_track(path):
    if path.suffix.lower() != ".m4a":
        yield path
        return
    import av
    import tempfile
    # Anonymous scratch space is closed by the OS even when the job is killed.
    with tempfile.TemporaryFile() as stream:
        with av.open(str(path), format="mov", options={"protocol_whitelist":"file"}) as container, wave.open(stream, "wb") as out:
            out.setparams((1, 2, 48000, 0, "NONE", ""))
            resampler = av.AudioResampler(format="s16", layout="mono", rate=48000)
            for frame in container.decode(audio=0):
                for chunk in resampler.resample(frame):
                    out.writeframesraw(chunk.to_ndarray().tobytes())
            for chunk in resampler.resample(None):
                out.writeframesraw(chunk.to_ndarray().tobytes())
            if not out.getnframes():
                raise ValueError("Empty M4A")
        yield ImportedAudio(path, stream)


def language_for(model, path, fixed):
    if not model.model.is_multilingual:
        if fixed not in (None, "en"):
            raise ValueError("Select a multilingual model for this language")
        return "en"
    if fixed:
        return fixed
    import numpy as np
    scores = Counter()
    with (path.pcm() if hasattr(path, "pcm") else wave.open(str(path), "rb")) as wav:
        if (wav.getnchannels(), wav.getframerate(), wav.getsampwidth()) != (1, 48000, 2):
            raise ValueError("Expected 48 kHz mono PCM16")
        length = wav.getnframes()
        block = 30 * 48000
        count = min(12, (length + block - 1) // block)
        attempted = set()

        def read_window(start):
            wav.setpos(start)
            samples = np.frombuffer(wav.readframes(block), dtype="<i2")
            usable = len(samples) // 3 * 3
            if usable < 3:
                return None
            audio = samples[:usable].astype("float32").reshape(-1, 3).mean(axis=1) / 32768
            return audio if np.max(np.abs(audio)) >= 0.003 else None

        def vote(start, audio):
            if start in attempted or len(attempted) >= 12:
                return
            attempted.add(start)
            language, confidence, _ = model.detect_language(audio=audio)
            if confidence >= 0.5:
                scores[language] += confidence

        for index in range(count):
            start = max(0, length - block) * index // max(count - 1, 1)
            audio = read_window(start)
            if audio is not None:
                vote(start, audio)
        if scores:
            return scores.most_common(1)[0][0]

        # Reuse any unspent votes when sparse speech fell between sample windows.
        from faster_whisper.vad import get_speech_timestamps
        speech = False
        for start in range(0, length, block):
            audio = read_window(start)
            if audio is not None and get_speech_timestamps(audio):
                speech = True
                vote(start, audio)
                if len(attempted) >= 12:
                    break
        if scores:
            return scores.most_common(1)[0][0]
        if speech:
            raise ValueError(f"Uncertain language on {path.stem}. Choose a fixed language and retry.")
        return None


if "unique_turns" not in globals():
    if __package__:
        from .echo import unique_turns, split_pauses
    else:
        from echo import unique_turns, split_pauses


def merge(turns):
    for at, _, name, text in unique_turns(turns):
        yield f"[{int(at)//60:02d}:{int(at)%60:02d}] {name}: {text}"


def aligned_turns(segments):
    """Attach a short continuation to an unfinished sentence on the same track."""
    from types import SimpleNamespace
    pending = None
    for segment in segments:
        if not segment.text.strip():
            continue
        if (pending and 0 <= segment.start - pending.end <= 0.25
                and segment.end - segment.start < 1.6
                and not pending.text.rstrip().endswith((".", "?", "!", "…"))
                and not segment.text.lstrip().startswith(("-", "—"))):
            pending = SimpleNamespace(start=pending.start, end=segment.end,
                                      text=pending.text.rstrip()+" "+segment.text.strip())
        else:
            if pending:
                yield pending
            pending = segment
    if pending:
        yield pending


def audio_parts(path, seconds=300):
    """Reuse a mono 16 kHz buffer. The consumer must finish each part before advancing."""
    import av
    import numpy as np
    rate = 16000
    limit = seconds * rate
    with (path.pcm() if hasattr(path, "pcm") else wave.open(str(path), "rb")) as source:
        if (source.getnchannels(), source.getframerate(), source.getsampwidth()) != (1, 48000, 2):
            raise ValueError("Expected 48 kHz mono PCM16")
        length = source.getnframes()
        duration = length / 48000
        if duration <= seconds:
            yield str(path), 0, duration
            return
        # Keep one resampler for the track so filtering is continuous across cuts.
        resampler = av.AudioResampler(format="s16", layout="mono", rate=rate)
        buf = np.empty(limit, dtype=np.float32)
        used = offset = 0
        remaining = length
        while True:
            frame = None
            if remaining:
                raw = source.readframes(min(48000, remaining))
                if not raw or len(raw) % 2:
                    raise ValueError("Truncated WAV")
                remaining -= len(raw) // 2
                frame = av.AudioFrame.from_ndarray(np.frombuffer(raw, dtype="<i2").reshape(1, -1),
                                                   format="s16", layout="mono")
                frame.sample_rate = 48000
            for part in resampler.resample(frame):
                samples = part.to_ndarray().ravel()
                while len(samples):
                    count = min(len(samples), limit - used)
                    np.multiply(samples[:count], 1 / 32768, out=buf[used:used + count])
                    used += count
                    samples = samples[count:]
                    if used == limit:
                        # Cut inside a low-energy 400 ms interval. Keep at least
                        # one second for a trailing part and carry all unconsumed audio.
                        stop = limit - rate
                        span = min(20 * rate, limit // 2)
                        tail = buf[stop - span:stop]
                        power = np.square(tail).reshape(-1, rate // 10).mean(axis=1)
                        scores = np.convolve(power, np.ones(4), mode="valid")
                        index = len(scores) - 1 - int(np.argmin(scores[::-1]))
                        end = stop - span + (index + 2) * (rate // 10)
                        yield buf[:end], offset / rate, duration
                        used -= end
                        offset += end
                        buf[:used] = buf[end:limit]
            if frame is None:
                break
        if used:
            yield buf[:used], offset / rate, duration


def decode_parts(model, path, language, voices, bounded):
    from types import SimpleNamespace
    parts = audio_parts(path) if bounded else [(str(path), 0, 0)]
    for audio, offset, duration in parts:
        progress("decode", path.stem, offset, duration)
        segments, info = model.transcribe(
            audio, language=language, vad_filter=True, word_timestamps=True,
            vad_parameters={"min_silence_duration_ms": int(os.getenv("OPENVOXIS_SILENCE", "2000")),
                            "min_speech_duration_ms": int(os.getenv("OPENVOXIS_MIN_SPEECH", "0"))},
            no_speech_threshold=int(os.getenv("OPENVOXIS_NO_SPEECH", "60")) / 100,
            condition_on_previous_text=os.getenv("OPENVOXIS_PREVIOUS_TEXT") == "1")
        last = -1
        for segment in split_pauses(segments, int(os.getenv("OPENVOXIS_SILENCE", "2000"))):
            end = offset + getattr(segment, "end", 0)
            if int(end) > last:
                progress("voices" if voices else "decode", path.stem, end,
                         duration or getattr(info, "duration", 0))
                last = int(end)
            yield SimpleNamespace(start=offset + segment.start, end=end, text=segment.text)


def transcript(model, paths, voices=None, heard=None, detect=False, durations=None):
    if durations is None:
        durations = {}
    durations.update({"decode": 0.0})
    lines = []
    for original in paths:
        with prepared_track(original) as path:
            language = os.getenv("OPENVOXIS_LANGUAGE") or None
            if detect:
                progress("language", path.stem)
                before = perf_counter()
                language = language_for(model, path, language)
                durations["language"] = durations.get("language", 0) + perf_counter() - before
                if language is None:
                    continue
            voice_seconds = 0.0
            started = perf_counter()
            segments = decode_parts(model, path, language, voices, detect)
            for segment in aligned_turns(segments) if voices else segments:
                if segment.text.strip():
                    if heard is not None:
                        heard.add(path.stem)
                    name = path.stem
                    if voices:
                        before = perf_counter()
                        name = voices.label(path, segment.start, segment.end)
                        voice_seconds += perf_counter() - before
                    lines.append((segment.start, path.stem, name, segment.text.strip()))
            durations["decode"] += max(0, perf_counter() - started - voice_seconds)
            if voices:
                durations["voices"] = durations.get("voices", 0) + voice_seconds
    if not lines:
        raise ValueError("No speech detected")
    return "\n".join(merge(lines))


if __name__ == "__main__":
    progress("models")
    from faster_whisper import WhisperModel

    model_path = Path(sys.argv[1])
    if not (model_path / "model.bin").is_file():
        raise ValueError("Missing local CTranslate2 model")
    boot = perf_counter()
    engine = WhisperModel(str(model_path), device="cpu", compute_type="int8", local_files_only=True)
    voices = None
    if os.getenv("OPENVOXIS_VOICES"):
        voices = Voices(os.environ["OPENVOXIS_VOICES"], json.load(sys.stdin.buffer))
    durations = {"models": perf_counter() - boot}
    heard = set()
    text = transcript(engine, [Path(p) for p in sys.argv[2:]], voices, heard, detect=True, durations=durations)
    progress("merge")
    if os.getenv("OPENVOXIS_STRUCTURED"):
        text = json.dumps({"text": text, "durations": durations, "complete": len(heard) == len(sys.argv[2:]), "profiles": voices.new if voices else {},
                           "examples": voices.examples if voices else {}})
    sys.stdout.buffer.write(text.encode("utf-8"))
