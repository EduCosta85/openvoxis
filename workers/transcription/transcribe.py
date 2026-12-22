"""Offline, explicitly selected faster-whisper model. No automatic downloads."""
from pathlib import Path
import sys
import json
import wave
from time import perf_counter
from collections import Counter
import os


def progress(stage, track="", position=0, total=0):
    if os.getenv("OPENVOXIS_PROGRESS") == "1":
        print("OV_PROGRESS " + json.dumps(dict(stage=stage, track=track, position=int(position),
                                                  total=int(total))), file=sys.stderr, flush=True)


def language_for(model, path, fixed):
    if not model.model.is_multilingual:
        if fixed not in (None, "en"):
            raise ValueError("Select a multilingual model for this language")
        return "en"
    if fixed:
        return fixed
    import numpy as np
    scores = Counter()
    with wave.open(str(path), "rb") as wav:
        if (wav.getnchannels(), wav.getframerate(), wav.getsampwidth()) != (1, 48000, 2):
            raise ValueError("Expected 48 kHz mono PCM16")
        length = wav.getnframes()
        block = 30 * 48000
        count = min(12, (length + block - 1) // block)
        for index in range(count):
            start = max(0, length - block) * index // max(count - 1, 1)
            wav.setpos(start)
            samples = np.frombuffer(wav.readframes(block), dtype="<i2")
            usable = len(samples) // 3 * 3
            if usable < 3:
                continue
            audio = samples[:usable].astype("float32").reshape(-1, 3).mean(axis=1) / 32768
            if np.max(np.abs(audio)) < 0.003:
                continue
            language, confidence, _ = model.detect_language(audio=audio)
            if confidence >= 0.5:
                scores[language] += confidence
        if scores:
            return scores.most_common(1)[0][0]
        # Sparse language sampling can miss speech between windows. Never publish
        # a partial replacement when speech exists but its language is unknown.
        from faster_whisper.vad import get_speech_timestamps
        wav.rewind()
        while raw := wav.readframes(block):
            samples = np.frombuffer(raw, dtype="<i2")
            usable = len(samples) // 3 * 3
            if usable < 3:
                break
            audio = samples[:usable].astype("float32").reshape(-1, 3).mean(axis=1) / 32768
            if np.max(np.abs(audio)) >= 0.003 and get_speech_timestamps(audio):
                raise ValueError(f"Uncertain language on {path.stem}. Choose a fixed language and retry.")
        return None


if "unique_turns" not in globals():
    if __package__:
        from .echo import unique_turns
    else:
        from echo import unique_turns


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


def transcript(model, paths, voices=None, heard=None, detect=False, durations=None):
    if durations is None:
        durations = {}
    durations.update({"decode": 0.0})
    lines = []
    for path in paths:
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
        progress("decode", path.stem)
        segments, info = model.transcribe(str(path), language=language, vad_filter=True, word_timestamps=True,
            vad_parameters={"min_silence_duration_ms": int(os.getenv("OPENVOXIS_SILENCE", "2000"))},
                                       condition_on_previous_text=False)
        last = -1
        for segment in aligned_turns(segments) if voices else segments:
            second = int(getattr(segment, "end", 0))
            if second > last:
                progress("voices" if voices else "decode", path.stem, second, getattr(info, "duration", 0))
                last = second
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
