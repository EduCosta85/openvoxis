"""Optional, local-only enrollment with independent ECAPA and ResNet votes."""
import json
import os
import wave
from pathlib import Path


def choose(scores, minimum=0.55, margin=0.08):
    if not scores:
        return None
    votes = []
    for column in zip(*scores):
        order = sorted(range(len(column)), key=column.__getitem__, reverse=True)
        first = order[0]
        if column[first] < minimum:
            return None
        if len(order) > 1 and column[first] - column[order[1]] < margin:
            return None
        votes.append(first)
    return votes[0] if len(set(votes)) == 1 else None


def example(samples, key, source, start, duration):
    # References only. Never keep two previews covering the same utterance.
    length = min(6000, int(duration * 1000))
    if length < 1000:
        return
    candidate = (source, max(0, int(start * 1000)), length)
    ranked = sorted([*samples.get(key, []), candidate], key=lambda x: (-x[2], x[1]))
    selected = []
    for channel, at, size in ranked:
        if all(at >= t + n or at + size <= t for _, t, n in selected):
            selected.append((channel, at, size))
        if len(selected) == 3:
            break
    samples[key] = selected


def preview_interval(audio, np):
    # Prefer a contiguous stretch with speech, little silence and no sustained clipping.
    blocks = audio[:len(audio) // 4800 * 4800].reshape(-1, 4800)
    loud = np.sqrt(np.mean(blocks * blocks, axis=1))
    usable = (loud >= 0.003) & (np.mean(np.abs(blocks) >= 0.999, axis=1) < 0.01)
    active = np.flatnonzero(usable)
    if len(active) < 6:
        return None
    runs = np.split(active, np.flatnonzero(np.diff(active) > 5) + 1)
    best = None
    for run in runs:
        for first in run:
            window = run[(run >= first) & (run < first + 60)]
            size = int(window[-1] - first + 1)
            if size >= 10 and len(window) * 2 >= size:
                score = (len(window), -size, -int(first))
                if best is None or score > best[0]:
                    best = (score, int(first) / 10, size / 10)
    return best[1:] if best else None


class Voices:
    def __init__(self, root, profiles):
        from speechbrain.inference.speaker import EncoderClassifier
        import numpy as np
        self.np = np
        self.models = []
        self.bank = {key: [np.array(v) for v in pair] for key, pair in profiles.items()}
        self.new = {}
        self.examples = {}
        for name in ("ecapa", "resnet"):
            directory = Path(root) / ("speechbrain-" + name)
            if not all((directory / f).is_file() for f in ["hyperparams.yaml", "embedding_model.ckpt"]):
                raise FileNotFoundError(f"Missing local {name} voice model")
            self.models.append(EncoderClassifier.from_hparams(
                source=str(directory), savedir=str(Path(os.environ["OPENVOXIS_VOICE_CACHE"]) / name),
                overrides={"pretrained_path": str(directory)}))

    def label(self, path, start, end):
        import torch
        import uuid
        np = self.np
        if end - start < 1:
            return path.stem
        with (path.pcm() if hasattr(path, "pcm") else wave.open(str(path), "rb")) as wav:
            wav.setpos(int(start * 48000))
            raw = wav.readframes(int(min(end - start, 8) * 48000))
        audio = np.frombuffer(raw, dtype="<i2").astype("float32") / 32768
        if len(audio) < 48000 or np.max(np.abs(audio)) < 0.005:
            return path.stem
        mono = audio[:len(audio)//3*3].reshape(-1, 3).mean(axis=1)
        pair = []
        with torch.inference_mode():
            for model in self.models:
                vector = model.encode_batch(torch.from_numpy(mono)[None]).flatten().cpu().numpy()
                norm = np.linalg.norm(vector)
                if not np.isfinite(norm) or norm == 0:
                    raise ValueError("Invalid voice embedding")
                pair.append(vector / norm)
        scores = [[float(a @ b) for a, b in zip(pair, previous)] for previous in self.bank.values()]
        index = choose(scores, minimum=int(os.getenv("OPENVOXIS_MINIMUM", "55")) / 100)
        key = list(self.bank)[index] if index is not None else "voice-" + uuid.uuid4().hex
        interval = preview_interval(audio, np)
        if interval:
            example(self.examples, key, path.stem, start + interval[0], interval[1])
        if index is not None:
            return key
        self.bank[key] = pair
        self.new[key] = [x.tolist() for x in pair]
        return key
