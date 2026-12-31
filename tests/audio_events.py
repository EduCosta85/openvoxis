"""Optional macOS integration check using local speech synthesis, Whisper and Ollama."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import wave

from faster_whisper import WhisperModel

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from workers.assistant.benchmark import benchmark
from workers.transcription.transcribe import transcript

SCRIPTS = {
    "Portuguese": [
        ("topic", "Estamos discutindo a reforma da biblioteca."),
        ("decision", "Decidimos abrir as portas no sábado."),
        ("question", "Quantos livros ainda estão nas caixas?"),
        ("task", "Eu vou enviar a lista amanhã."),
        ("clarification", "Ou seja, teremos mais espaço para as crianças."),
    ],
    "English": [
        ("topic", "We are discussing the community garden."),
        ("decision", "We agreed to plant more vegetables."),
        ("question", "How many volunteers do we need?"),
        ("task", "I will prepare a map of the garden."),
        ("clarification", "To clarify, the water is free."),
    ],
}


def synthesize(directory, language, voice):
    target = directory / "system.wav"
    labels = []
    with wave.open(str(target), "wb") as output:
        output.setparams((1, 2, 48000, 0, "NONE", "NONE"))
        for index, (kind, text) in enumerate(SCRIPTS[language]):
            source = directory / f"{index}.aiff"
            subprocess.run(["say", "-v", voice, "-o", str(source), text], check=True)
            pcm = subprocess.check_output(["ffmpeg", "-v", "error", "-i", str(source),
                                           "-ac", "1", "-ar", "48000", "-f", "s16le", "-"])
            at = index * 13 + 1
            if not pcm or at * 48000 < output.tell():
                raise ValueError("Synthetic voice missing or too slow for the test clock")
            labels.append(dict(kind=kind, text=text, at=at))
            output.writeframesraw(bytes(2 * (at * 48000 - output.tell())) + pcm)
        output.writeframesraw(bytes(96000))
    return target, labels


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--whisper", required=True, type=Path)
    parser.add_argument("--model", required=True)
    parser.add_argument("--pt-voice", default="Luciana")
    parser.add_argument("--en-voice", default="Samantha")
    args = parser.parse_args()
    os.environ.pop("OPENVOXIS_LANGUAGE", None)
    os.environ["OPENVOXIS_SILENCE"] = "2000"
    whisper = WhisperModel(str(args.whisper.resolve()), device="cpu", compute_type="int8",
                           local_files_only=True, cpu_threads=3)
    failed = False
    for language, voice in [("Portuguese", args.pt_voice), ("English", args.en_voice)]:
        with tempfile.TemporaryDirectory() as directory:
            path, labels = synthesize(Path(directory), language, voice)
            decoded = transcript(whisper, [path], detect=True)
        reference = "\n".join(f"[00:{e['at']:02d}] system: {e['text']}" for e in labels)
        for name, lines in [("reference", reference), ("whisper", decoded)]:
            cases = [dict(transcript=lines, language=language, labels=labels)]
            scores = benchmark(cases, args.model, by_kind=True)
            row = scores["all/combined"]
            print(language, name, json.dumps(row))
            failed |= row["matched"] != len(labels) or row["returned"] != len(labels)
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
