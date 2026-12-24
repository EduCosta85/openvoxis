"""Offline three-speaker regression. Only use synthetic or consented input."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import wave

ROOT = Path(__file__).resolve().parents[1]
RATE = 48000


def mix(folder, take, channels, destination):
    track = bytearray(RATE * 2 * 26)
    for offset, speaker in channels:
        with wave.open(str(folder / f"{speaker}-{take}.wav"), "rb") as wav:
            if (wav.getframerate(), wav.getnchannels(), wav.getsampwidth()) != (RATE, 1, 2):
                raise ValueError("Expected mono PCM16 at 48 kHz")
            if not 5 * RATE <= wav.getnframes() <= 11 * RATE:
                raise ValueError("Use 5 to 11 second clips")
            data = wav.readframes(wav.getnframes())
        at = offset * RATE * 2
        track[at:at + len(data)] = data
    with wave.open(str(destination), "wb") as wav:
        wav.setparams((1, 2, RATE, 0, "NONE", "NONE"))
        wav.writeframes(track)


def run(args, folder):
    files = ["speakers/identify.py", "transcription/echo.py", "transcription/transcribe.py"]
    source = "\n".join((ROOT / "workers" / p).read_text(encoding="utf8") for p in files)
    tracks = [folder / "mic.wav", folder / "system.wav"]
    command = [sys.executable, "-I", "-c", source, str(args.model.resolve()), *map(str, tracks)]
    env = dict(os.environ, HF_HUB_OFFLINE="1", OPENVOXIS_STRUCTURED="1",
               OPENVOXIS_VOICES=str(args.voices.resolve()), OPENVOXIS_VOICE_CACHE=str(folder / "cache"),
               OPENVOXIS_LANGUAGE=args.language, OPENVOXIS_MINIMUM="55")
    bank = {}
    expected = None
    for take in range(2):
        mix(args.clips, take, [(0, 0), (14, 2)], tracks[0])
        mix(args.clips, take, [(2, 1)], tracks[1])
        output = subprocess.check_output(command, env=env, input=json.dumps(bank).encode(), timeout=300)
        result = json.loads(output)
        bank.update(result["profiles"])
        labels = re.findall(r"^\[\d+:\d+\] (voice-[0-9a-f]+): ", result["text"], re.MULTILINE)
        order = list(dict.fromkeys(labels))
        print(f"Take {take + 1}, {len(bank)} profiles, {len(labels)} labeled turns")
        if not result["complete"] or len(bank) != 3 or len(order) != 3 or len(labels) != len(result["text"].splitlines()):
            raise RuntimeError("Expected speech on both tracks with three distinct speakers")
        if expected is not None and order != expected:
            raise RuntimeError("Speaker order changed across meetings")
        for key in order:
            previews = result["examples"].get(key, [])
            if not 1 <= len(previews) <= 3:
                raise RuntimeError("Missing or excessive voice previews")
            for track, start, size in previews:
                if track not in ("mic", "system") or start < 0 or not 1000 <= size <= 6000 or start + size > 26000:
                    raise RuntimeError("Invalid voice preview bounds")
        expected = order


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("clips", "model", "voices"):
        parser.add_argument(arg, type=Path)
    parser.add_argument("--language", choices=["pt", "en"], default="pt")
    with tempfile.TemporaryDirectory() as tmp:
        run(parser.parse_args(), Path(tmp))
