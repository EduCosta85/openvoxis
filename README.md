# OpenVoxis

Local-first meeting intelligence for macOS and Windows.

**Developer preview.** Choose a microphone, system output or both and press Record. With neither selected, the timer runs in simulation mode. Expand a history entry for independent playback, title, notes, tags, favorites and offline transcription. Search across saved content.

Capture is experimental. Test your device and permissions before relying on it. Images are added only on request. Review audio deadlines before deleting media. No cloud account is required.

[Português](docs/pt-BR.md) · [Functional audit (PT-BR)](docs/auditoria-funcional.md) · [Architecture](docs/architecture.md) · [Contributing](CONTRIBUTING.md)

## Run locally

Install Git, stable Rust (1.89+), Node.js 24, pnpm 11 and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS. Use uv for the Python contract tests.

~~~sh
git clone https://github.com/EduCosta85/openvoxis.git
cd openvoxis
pnpm install --frozen-lockfile
pnpm desktop
~~~

The Tauri window provides the Rust session commands. Opening the Vite URL alone cannot access them. The application stores metadata in demo.sqlite and separate 48 kHz mono PCM recordings and optional compressed imports under meetings/<id>/ in the app data directory for io.github.educosta85.openvoxis. Quitting during capture marks the session interrupted on next launch. The WAV header is checkpointed about once per second. On restart, queued interrupted native recordings with an unset duration are checked for stale WAV sizes. Recovery uses complete PCM samples already on disk. Audio that never reached the file is lost.

## Working with meetings

- Select sources, switch microphone while recording, mute individual tracks, mark a moment and follow provisional text. The Teams reminder is opt-in and checks Teams input activity and English and Portuguese window titles. Always confirm recording yourself.
- Import multiple media files or select a legacy Recorder *_transcript.json file. New media imports default to AAC in M4A at 96 kb/s. Uncheck the M4A option to use PCM WAV. Legacy session imports retain the WAV conversion path. Speech analysis of a compressed import temporarily needs about 346 MB per hour of local scratch space. M4A voice previews require FFmpeg. FFmpeg must be on PATH or set OPENVOXIS_FFMPEG to its executable. The importer looks for adjacent metadata, notes and M4A tracks. Check Include Recorder screenshots and OCR to migrate adjacent screen events and available PNG or HEIC images. HEIC conversion uses sips on Mac and requires compatible FFmpeg support elsewhere. OCR remains readable if an image cannot be converted. A new session is created on each import. Originals stay in place.
- Review linked playback, timestamped text, notes, tags and favorites. Attach a PNG or select a screen region on macOS. Window capture on macOS optionally uses lossy HEIC after OCR, keeping PNG if encoding fails. Windows saves PNG. During recording you can also select one visible window for periodic snapshots. OCR runs locally. The entire window can be saved, including chats and content changes. Stop snapshots before switching sensitive content into that window. Deleting images preserves recognized text.
- Use the assistant on demand or collect new speech during capture after pauses or speaker changes. When a local Ollama model has been selected, automatic collection defaults to on for live transcription. Change the default under Local diagnostics or uncheck it for the next meeting. Only new or revised speech is submitted in each automatic pass. The scheduler targets 30–90 seconds, can defer to three minutes if live decoding is behind, and waits for any active request to finish. A failed pass pauses collection and can be retried by re-enabling it. Enabling automatic collection schedules a local review after final transcription. Unfinished reviews resume when the desktop app reopens. Assistant requests can be interrupted and time out after five minutes. Review quoted evidence before accepting suggestions. Ask questions, include selected text files or search previous local meetings. Export an HTML report.

## Optional workers

For CPU transcription, install uv and choose Local diagnostics → Transcription model → Install and use CPU runtime. This downloads Python 3.13 if needed and installs the hash-locked packages into the app data directory. The managed runtime takes priority until you select external Python. It excludes speaker matching.

For a developer-managed setup, install a Python 3.13 environment with `uv sync --locked --all-packages --extra cpu`. Add `--extra voices` for speaker matching. Launch the desktop app from the configured environment.

Local diagnostics → Transcription model lets you select a trusted local directory or explicitly download multilingual Whisper weights via Hugging Face. Downloads require network access. The app loads downloaded weights on CPU before saving the selection. This overrides OPENVOXIS_MODEL until you restore the environment setting. Cached weights remain on disk. Choose a separate lightweight model for live text or share the final model. Speech settings control minimum silence, speaker similarity and cross-channel text deduplication.

When speaker identification is enabled, new transcripts can provide voice previews for comparing profiles before merging. Up to three non-overlapping previews can come from one meeting. Each references one to six seconds of the original recording. The desktop app reads just that range into memory for playback. Existing single previews remain available after upgrade. Run transcription again with speaker identification enabled to find more excerpts. No audio copy is stored. Removing the source recording makes that excerpt unavailable. Voice embeddings remain in the voice library.

| Variable | Purpose |
| --- | --- |
| OPENVOXIS_PYTHON | Absolute path to the virtual environment's Python executable |
| OPENVOXIS_MODEL | Absolute directory for a local faster-whisper CTranslate2 model. Use multilingual weights for Portuguese. |
| OPENVOXIS_VOICES | Optional trusted directory containing speechbrain-ecapa and speechbrain-resnet, each with SpeechBrain hyperparameters and weights. Enable only with permission to retain voice profiles. |
| OPENVOXIS_OLLAMA_PORT | Local Ollama port, default 11434. Choose a local generation model in the assistant. |

Final processing runs on stop, import and reopening pending sessions. A failed attempt preserves the previous transcript. After three unsuccessful processing attempts use manual transcription. Voice matching requires agreement from both encoders when enabled. Without enrollment, labels represent input sources. Matching is approximate. Deleting a meeting does not erase the global speaker bank.

The first complete transcription proposes a 30-day audio review. Expiration requires confirmation. Incomplete text protects media from expiration. Manual permanent deletion is separate. Meeting data lives locally in plaintext. Only use trusted model directories. The assistant passes selected context to your loopback Ollama service. Check its configuration before using sensitive content.

[Feature coverage and gaps](docs/coverage.md) · [Hardware checks](docs/audio.md)

## License

OpenVoxis is licensed under the [Apache License, Version 2.0](LICENSE). Third-party libraries and model weights retain their respective licenses.

### Optional sources for chat

Select Git or MCP for an individual question. Those choices start off and reset after a response. Automatic collection skips both. [Source setup and privacy](docs/connectors.md).

## Preview packages

Maintainers can run **Desktop preview packages** manually in Actions on a reviewed commit. It builds optimized macOS and Windows packages with a commit ID and checksums. Download the matching artifact from the workflow run. Read [preview installation and limitations](docs/preview.md) before testing. The workflow never publishes a release.
