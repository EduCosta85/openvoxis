# Architecture

React renders snapshots from Tauri. Desktop commands compose Rust crates for session state, platform audio and SQLite persistence. A lock prevents a second instance from recovering an active session. A monotonic clock anchored to UTC aligns recordings. Each channel writes through a bounded queue. The live reader sees checkpointed WAV headers and emits revisions independently of final processing.

| Module | Responsibility |
| --- | --- |
| apps/desktop | UI in English and Brazilian Portuguese, lifecycle, file dialogs, worker supervision |
| crates/meeting-core | Shared session and clock types |
| crates/platform | CPAL capture, recovery, metering, sample conversion and WAV checkpoints |
| crates/storage | Sessions, queue, notes, assistant state, voice profiles and atomic text replacement |
| crates/worker-host and contracts/v1 | Experimental handshake fixtures, separate from the current process launchers |
| native | Apple Vision and Windows OCR |
| workers/transcription | Live and final offline inference |
| workers/speakers | Optional dual-model embeddings and matching |
| workers/assistant | Local JSON generation and evidence verification |

For a new source, add a scoped read-only command returning a display label and bounded text. Follow the document picker in meeting.rs. Only send selected excerpts to the configured model. Add tests for denied access and absent evidence. Keep devices and network services out of required unit tests. Never commit meeting data, models or machine paths.
