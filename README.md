# OpenVoxis

Local-first meeting intelligence for macOS and Windows.

**Developer preview.** Choose the default microphone, system output or both and press Record. With neither selected, the timer runs in simulation mode. Expand a history entry for independent playback, title, notes, tags, favorites and offline transcription. Search across saved content.

Capture is experimental. Test your device and permissions before relying on it. This preview keeps local audio until manually removed. No screen capture, accounts or automatic uploads.

[Português](docs/pt-BR.md) · [Architecture](docs/architecture.md) · [Contributing](CONTRIBUTING.md)

## Run locally

Install Git, stable Rust (1.89+), Node.js 24, pnpm 11 and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS. Use uv for the Python contract tests.

~~~sh
git clone https://github.com/EduCosta85/openvoxis.git
cd openvoxis
pnpm install --frozen-lockfile
pnpm desktop
~~~

The Tauri window provides the Rust session commands. Opening the Vite URL alone cannot access them. The application stores metadata in demo.sqlite and separate 48 kHz mono PCM files under meetings/<id>/ in the app data directory for io.github.educosta85.openvoxis. Quitting during capture marks the session interrupted on next launch. The WAV header is checkpointed about once per second. A crash can lose the latest unflushed audio.

## Optional local transcription

Install the CPU worker with `uv sync --locked --all-packages --extra cpu`. Set OPENVOXIS_PYTHON to the absolute path of the virtual environment's Python executable and OPENVOXIS_MODEL to a local faster-whisper CTranslate2 model directory. Restart the app from that environment. The worker runs only on request, uses local files and never substitutes a model. Track labels indicate audio sources, not identified speakers.

## Current limits

No device hot swap, echo removal, drift compensation, automatic retention or automatic speaker recognition yet. The Windows and macOS CI jobs compile without accessing devices. See [hardware checks](docs/audio.md).

## Roadmap

1. Prove synchronized microphone and system audio on both platforms.
2. Benchmark portable transcription and add speaker recognition.
3. Build the meeting library, notes, screen timeline and assistant.
4. Document connectors and validate installers on clean machines.

## License

OpenVoxis is licensed under the [Apache License, Version 2.0](LICENSE). Third-party libraries and model weights retain their respective licenses.
