# Desktop preview acceptance matrix

Each row describes a working path and its remaining acceptance criteria. CI compiles on macOS and Windows and runs synthetic fixtures. Device behavior and model quality require separate tests.

| Area | Implemented path | Remaining for parity |
| --- | --- | --- |
| A01–A03 Audio | Two mono WAV writers, meters, source mute, saved input choice and mid-session microphone switching, optional macOS AVAudioEngine voice processing, partial startup and reconnection on error, silence for gaps and live and final text deduplication | Measure long-session drift, automatic rate changes, full duplex hardware and acoustic cancellation quality |
| A04–A05 Lifecycle | Teams input activity and window heuristics, in-app prompts, minimize during capture, PCM header recovery, restored duration and pending queue | Verify real Teams sharing, nonactivating panel, validate microphone ownership and test power loss |
| T01–T04 Transcription | Isolated live process, rolling revisions, optional provisional speaker labels, final per-track language voting, fixed languages, separate live model, silence control, persistent queue pause, retry counters, batch import, timezone and date extraction | Stable IDs across overlapping speech, measured accuracy and latency |
| V01–V02 Voices | Optional dual embeddings with adjustable similarity, persistent identities, rename, merge, preview from source audio and search | Validate multiple speakers, model compatibility, thresholds and audition playback on both platforms. No enrollment from real participants in automated tests |
| B01–B05 Library | Search, favorites, tags, notes, metadata suggestions, playback, current utterance highlighting, timed jumps and deletion | Rich note editor, text formatting and detailed processing progress |
| S01–S02 Screens | Opt-in periodic window snapshots, experimental selected Teams window sharing signals and presenter changes, exact duplicate removal, explicit PNGs, interactive Mac region selection, timestamped OCR, interleaved speech, notes and screen timeline, playback links, expandable images, independent image deletion, opt-in legacy events and images, manual local vision descriptions | Validate real Teams versions, crop shared content, perceptual deduplication, automatic figure selection and migration validation with real archives |
| I01–I03 Assistant | Agenda, glossary, global mark, evidence checks, editable items, pause-aware collection with one request at a time, title/tags, HTML report, changed quote warnings, opt-in serialized background review and restart recovery | Item lifecycle reconciliation, final-pass evaluation and larger labeled corpora |
| I04–I06 Sources | Local meeting search, chosen text documents, source excerpts, indexed Git files, opt-in local MCP search, request interruption, five-minute deadline, history and replay CLI | Context planning and broader evaluation |
| D01–D04 Operations | Explicit audio review, retention safeguards, manual cleanup, model directory picker, isolated CPU worker installation via uv, explicit Whisper downloads, Windows NSIS and macOS app smoke builds, queue, process CPU/RAM, system GPU and per-meeting timing graphs | Windows GPU hardware validation, automatic policies, signed distribution, clean-machine validation and legacy config recovery |

## Manual release gates

Test with synthetic meetings on actual hardware. Compare time offsets at start and finish. Repeat with microphone permission refused, unplugged devices, suspension, missing models, unreadable inputs, interrupted transcription and a full disk. Confirm permissions, packaging, privacy defaults and offline behavior independently for both systems. Do not infer hardware support from a successful compile.
