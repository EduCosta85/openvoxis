"""Offline, explicitly selected faster-whisper model. No automatic downloads."""
from pathlib import Path
import sys
import json
import wave
from collections import Counter
import os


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
    return scores.most_common(1)[0][0] if scores else None


if "unique_turns" not in globals():
    if __package__:
        from .echo import unique_turns
    else:
        from echo import unique_turns


def merge(turns):
    for at, _, name, text in unique_turns(turns):
        yield f"[{int(at)//60:02d}:{int(at)%60:02d}] {name}: {text}"


def transcript(model, paths, voices=None, heard=None, detect=False):
    lines = []
    for path in paths:
        language = os.getenv("OPENVOXIS_LANGUAGE") or None
        if detect:
            language = language_for(model, path, language)
            if language is None:
                continue
        segments, _ = model.transcribe(str(path), language=language, vad_filter=True,
            vad_parameters={"min_silence_duration_ms": int(os.getenv("OPENVOXIS_SILENCE", "2000"))},
                                       condition_on_previous_text=False)
        for segment in segments:
            if segment.text.strip():
                if heard is not None:
                    heard.add(path.stem)
                name = voices.label(path, segment.start, segment.end) if voices else path.stem
                lines.append((segment.start, path.stem, name, segment.text.strip()))
    if not lines:
        raise ValueError("No speech detected")
    return "\n".join(merge(lines))


if __name__ == "__main__":
    from faster_whisper import WhisperModel

    model_path = Path(sys.argv[1])
    if not (model_path / "model.bin").is_file():
        raise ValueError("Missing local CTranslate2 model")
    engine = WhisperModel(str(model_path), device="cpu", compute_type="int8", local_files_only=True)
    voices = None
    if os.getenv("OPENVOXIS_VOICES"):
        voices = Voices(os.environ["OPENVOXIS_VOICES"], json.load(sys.stdin.buffer))
    heard = set()
    text = transcript(engine, [Path(p) for p in sys.argv[2:]], voices, heard, detect=True)
    if os.getenv("OPENVOXIS_STRUCTURED"):
        text = json.dumps({"text": text, "complete": len(heard) == len(sys.argv[2:]), "profiles": voices.new if voices else {},
                           "examples": voices.examples if voices else {}})
    sys.stdout.buffer.write(text.encode("utf-8"))
