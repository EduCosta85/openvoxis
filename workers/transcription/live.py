"""Tail the checkpointed PCM files, replacing provisional turns on every pass."""
import json
import os
import sys
import threading
from time import perf_counter
import wave
from pathlib import Path


if "unique_turns" not in globals():
    if __package__:
        from .echo import unique_turns
    else:
        from echo import unique_turns


def preview(turns):
    candidates = [(at, source, names[0] if names else source, text)
                  for track in turns.values() for at, source, text, *names in track]
    return [(at, name, text) for at, _, name, text in unique_turns(candidates)][-60:]


class Snapshots:
    """Keep revisions local to a track, including when echo filtering hides a turn."""
    def __init__(self):
        self.rows = {}
        self.counter = 0

    def update(self, turns):
        identities = {}
        for path, track in turns.items():
            old = list(self.rows.get(path, []))
            current = []
            for at, source, text, *names in track:
                name = names[0] if names else source
                choices = [(previous.casefold() != text.casefold(), abs(t-at), i)
                           for i, (t, previous, key) in enumerate(old) if abs(t-at) <= 0.8]
                if choices:
                    _, _, i = min(choices)
                    key = old.pop(i)[2]
                else:
                    self.counter += 1
                    key = f"{source}-{self.counter}"
                current.append((at, text, key))
                identities.setdefault((at,source,name,text), []).append(key)
            self.rows[path] = current
        result = []
        for turn in unique_turns([t for t, keys in identities.items() for _ in keys]):
            at, source, name, text = turn
            result.append((identities[turn].pop(0), at, name, text))
        return result[-60:]


def window(path, start):
    import numpy as np
    with wave.open(str(path), "rb") as wav:
        if wav.getnchannels() != 1 or wav.getframerate() != 48000 or wav.getsampwidth() != 2:
            raise ValueError("Expected 48 kHz mono PCM16")
        end = wav.getnframes()
        if end <= start:
            return start, None
        wav.setpos(start)
        pcm = np.frombuffer(wav.readframes(min(end - start, 840000)), dtype="<i2")
        size = len(pcm) // 3 * 3
        if size == 0:
            return start, None
        return start + size, pcm[:size].astype("float32").reshape(-1, 3).mean(axis=1) / 32768


def identify(voices, path, revised, ends, temporary):
    result = []
    for (at, source, text), end in zip(revised, ends):
        name = voices.label(path, at, end)
        if name in voices.new:
            name = temporary.setdefault(name, f"#{len(temporary)+1}")
        result.append((at, source, text, name))
    return result


def follow(model, paths, language, done, voices=None):
    temporary = {}
    snapshots = Snapshots()
    heads = {path: 0 for path in paths}
    turns = {path: [] for path in paths}
    def report(path, end, decode, voice=None):
        if os.getenv("OPENVOXIS_TIMING") != "1":
            return
        try:
            with wave.open(str(path),"rb") as wav:
                lag = max(0, wav.getnframes()-end)/48000
        except (OSError,EOFError,wave.Error):
            lag = None
        print("OV_TIMING "+json.dumps([path.stem, lag, decode, voice]),flush=True)

    while not done.is_set():
        for path in paths:
            head = heads[path]
            start = max(0, head - 14 * 48000)
            try:
                end, audio = window(path, start)
            except (EOFError, wave.Error, FileNotFoundError):
                continue
            if end < head + 168000 or audio is None:
                continue
            started=perf_counter()
            segments, _ = model.transcribe(audio, language=language, vad_filter=True,
            vad_parameters={"min_silence_duration_ms": int(os.getenv("OPENVOXIS_SILENCE", "2000"))},
                                           condition_on_previous_text=False)
            keep = [item for item in turns[path] if item[0] < start / 48000]
            accepted = [s for s in segments if s.text.strip()]
            revised = [(start / 48000 + s.start, path.stem, s.text.strip()) for s in accepted]
            turns[path] = (keep + revised)[-120:]
            heads[path] = end
            print(json.dumps(snapshots.update(turns)), flush=True)
            decoded=perf_counter()-started
            report(path,end,decoded)
            if voices and revised and not done.is_set():
                started=perf_counter()
                try:
                    ends = [start / 48000 + s.end for s in accepted]
                    labeled = identify(voices, path, revised, ends, temporary)
                    turns[path] = (keep + labeled)[-120:]
                    report(path,end,decoded,perf_counter()-started)
                    print(json.dumps(snapshots.update(turns)), flush=True)
                except Exception:
                    voices = None
                    print("VOICE_UNAVAILABLE", flush=True)
        done.wait(1)


if __name__ == "__main__":
    from faster_whisper import WhisperModel
    model = WhisperModel(sys.argv[1], device="cpu", compute_type="int8", local_files_only=True)
    voices = None
    if os.getenv("OPENVOXIS_LIVE_VOICES") == "1":
        profiles = json.loads(sys.stdin.buffer.readline())
        try:
            voices = Voices(os.environ["OPENVOXIS_VOICES"], profiles)
        except Exception:
            print("VOICE_UNAVAILABLE", flush=True)
    done = threading.Event()
    def watch_parent():
        sys.stdin.buffer.read()
        done.set()
    threading.Thread(target=watch_parent, daemon=True).start()
    follow(model, [Path(p) for p in sys.argv[2:]], os.getenv("OPENVOXIS_LANGUAGE") or None, done, voices)
