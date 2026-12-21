"""Offline, explicitly selected faster-whisper model. No automatic downloads."""
from pathlib import Path
import sys
import os


def transcript(model, paths, voices=None, heard=None):
    lines = []
    for path in paths:
        segments, _ = model.transcribe(str(path), language=os.getenv("OPENVOXIS_LANGUAGE") or None, vad_filter=True, condition_on_previous_text=False)
        for segment in segments:
            if segment.text.strip():
                if heard is not None:
                    heard.add(path.stem)
                name = voices.label(path, segment.start, segment.end) if voices else path.stem
                lines.append((segment.start, name, segment.text.strip()))
    if not lines:
        raise ValueError("No speech detected")
    return "\n".join(
        f"[{int(at)//60:02d}:{int(at)%60:02d}] {track}: {text}"
        for at, track, text in sorted(lines)
    )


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
    text = transcript(engine, [Path(p) for p in sys.argv[2:]], voices, heard)
    if os.getenv("OPENVOXIS_STRUCTURED"):
        text = json.dumps({"text": text, "complete": len(heard) == len(sys.argv[2:]), "profiles": voices.new if voices else {}})
    sys.stdout.buffer.write(text.encode("utf-8"))
