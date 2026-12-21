# OpenVoxis

Local-first meeting intelligence for macOS and Windows.

**Developer preview · Session simulator** — start a timer, stop it, and reopen the desktop app to see your local history. Quit during a simulation to test recovery. The next launch labels the unfinished session as interrupted.

This build captures no audio or screen content. It needs no account, AI model or cloud service. Native capture, transcription and the assistant are planned.

[Português](docs/pt-BR.md) · [Architecture](docs/architecture.md) · [Contributing](CONTRIBUTING.md)

## Run locally

Install Git, stable Rust (1.89+), Node.js 24, pnpm 11 and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS. Use uv for the Python contract tests.

~~~sh
git clone https://github.com/EduCosta85/openvoxis.git
cd openvoxis
pnpm install --frozen-lockfile
pnpm desktop
~~~

The Tauri window provides the Rust session commands. Opening the Vite URL alone cannot access them. The simulator saves IDs, timestamps, status and completed durations in demo.sqlite under the app data directory for io.github.educosta85.openvoxis.

## Roadmap

1. Prove synchronized microphone and system audio on both platforms.
2. Benchmark portable transcription and add speaker recognition.
3. Build the meeting library, notes, screen timeline and assistant.
4. Document connectors and validate installers on clean machines.

## License

License selection is pending. No open-source license has been granted yet.
