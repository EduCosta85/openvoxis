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
    # Keep only timing and channel. Deleting the WAV also removes the preview.
    length = min(6000, int(duration * 1000))
    if length >= 1000 and (key not in samples or samples[key][2] < length):
        samples[key] = (source, max(0, int(start * 1000)), length)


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
        with wave.open(str(path), "rb") as wav:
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
        if index is not None:
            key = list(self.bank)[index]
            example(self.examples, key, path.stem, start, len(audio) / 48000)
            return key
        key = "voice-" + uuid.uuid4().hex
        example(self.examples, key, path.stem, start, len(audio) / 48000)
        self.bank[key] = pair
        self.new[key] = [x.tolist() for x in pair]
        return key
