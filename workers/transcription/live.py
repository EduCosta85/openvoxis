"""Tail the checkpointed PCM files, replacing provisional turns on every pass."""
import json
import os
import sys
import threading
import wave
from pathlib import Path


if "unique_turns" not in globals():
    if __package__:
        from .echo import unique_turns
    else:
        from echo import unique_turns


def preview(turns):
    candidates = [(at, source, source, text) for track in turns.values() for at, source, text in track]
    return [(at, name, text) for at, _, name, text in unique_turns(candidates)][-60:]


def window(path, start):
    import numpy as np
    with wave.open(str(path), "rb") as wav:
        if wav.getnchannels() != 1 or wav.getframerate() != 48000 or wav.getsampwidth() != 2:
            raise ValueError("Expected 48 kHz mono PCM16")
        end = wav.getnframes()
        if end <= start:
            return start, None
        wav.setpos(start)
        pcm = np.frombuffer(wav.readframes(min(end - start, 18 * 48000)), dtype="<i2")
        size = len(pcm) // 3 * 3
        if size == 0:
            return start, None
        return start + size, pcm[:size].astype("float32").reshape(-1, 3).mean(axis=1) / 32768


def follow(model, paths, language, done):
    heads = {path: 0 for path in paths}
    turns = {path: [] for path in paths}
    while not done.is_set():
        for path in paths:
            head = heads[path]
            start = max(0, head - 5 * 48000)
            try:
                end, audio = window(path, start)
            except (EOFError, wave.Error):
                continue
            if end < head + 3 * 48000 or audio is None:
                continue
            segments, _ = model.transcribe(audio, language=language, vad_filter=True,
            vad_parameters={"min_silence_duration_ms": int(os.getenv("OPENVOXIS_SILENCE", "2000"))},
                                           condition_on_previous_text=False)
            keep = [item for item in turns[path] if item[0] < start / 48000]
            revised = [(start / 48000 + s.start, path.stem, s.text.strip())
                       for s in segments if s.text.strip()]
            turns[path] = (keep + revised)[-120:]
            heads[path] = end
            print(json.dumps(preview(turns)), flush=True)
        done.wait(1)


if __name__ == "__main__":
    from faster_whisper import WhisperModel
    model = WhisperModel(sys.argv[1], device="cpu", compute_type="int8", local_files_only=True)
    done = threading.Event()
    def watch_parent():
        sys.stdin.buffer.read()
        done.set()
    threading.Thread(target=watch_parent, daemon=True).start()
    follow(model, [Path(p) for p in sys.argv[2:]], os.getenv("OPENVOXIS_LANGUAGE") or None, done)
