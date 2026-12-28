# Desktop preview acceptance matrix

Each row describes a working path and its remaining acceptance criteria. CI compiles on macOS and Windows and runs synthetic fixtures. Device behavior and model quality require separate tests.

| Area | Implemented path | Remaining for parity |
| --- | --- | --- |
| A01–A03 Audio | Two mono WAV writers, meters, source mute, adding a second track during recording, saved input choice and mid-session microphone switching, optional live copy detection, macOS AVAudioEngine voice processing and duplex system mix, partial startup and reconnection on error, silence for gaps and live and final text deduplication | Measure long-session drift, physical route and sample-rate transitions, external duplex hardware and acoustic cancellation quality |
| A04–A05 Lifecycle | Teams input activity and window heuristics, in-app and floating confirmation prompts, macOS hide and Dock restore, Windows minimize during capture, finalize audio on quit, PCM header recovery, restored duration and pending queue | Verify real Teams sharing, verify window focus and panel interaction, validate microphone ownership and test power loss |
| T01–T04 Transcription | Isolated live process, rolling revisions with per-channel turn identifiers, optional provisional speaker labels, final per-track language voting, fixed languages and per-attempt override, separate live model, silence control, manual transcription mode, persistent queue pause, retry counters, batch import, timezone and date extraction | Validate identity continuity under overlapping speech, measured accuracy and latency |
| V01–V02 Voices | Optional dual embeddings with adjustable similarity, persistent identities, timeline and library rename, atomic group merge, up to three non-overlapping source previews even from one meeting, bounded in-memory playback and search | Validate multiple speakers, model compatibility, thresholds and audition playback on both platforms. No enrollment from real participants in automated tests |
| B01–B05 Library | Speaker and text filters, counts, reveal file, bounded speaker turns, optional speech following, timeline search, copy blocks and excerpts, favorites, tags, live and timestamped notes, inline formatting, section headings, lists and interactive task preview, metadata suggestions, playback, current utterance highlighting, timed jumps and deletion | Physical audio output checks and cancellation during long real sessions |
| S01–S02 Screens | Opt-in periodic window snapshots, experimental selected Teams window sharing signals and presenter changes, exact duplicate removal and optional near-duplicate filtering with matching OCR, explicit PNGs, interactive Mac region selection, timestamped OCR, interleaved speech, notes and screen timeline, playback links, expandable images, independent image deletion, opt-in legacy events and images, percentage window cropping before saving, optional OCR casing hints, manual and automatic local vision descriptions | Validate real Teams versions and accessibility bounds, tune visual thresholds on real recordings, figure selection accuracy and migration validation with real archives |
| I01–I03 Assistant | Pre-meeting agenda, coverage checklist, planned duration and ending reminder, glossary, global mark, evidence checks, editable and confirmable items, playback from evidence, pause-aware collection with one request at a time, title/tags, HTML report with optional opening, changed quote warnings, opt-in serialized background review and restart recovery, preserve manual edits, restore dismissed suggestions, live and final evaluation by kind | Larger labeled corpora and multilingual quality testing |
| I04–I06 Sources | Local meeting search, chosen text documents, source excerpts, indexed Git files, opt-in MCP HTTP and stdio search, ranked excerpts, batch lookup of up to eight chosen agenda topics and loopback section index adapter, explicitly saved cards, temporary document context during collection, request interruption, five-minute deadline, history and replay CLI | Broader evaluation and additional collection sources |
| D01–D04 Operations | Invalid preference recovery, cancellable per-track speech progress, hourly expired audio list, pending review safeguards, confirmed cleanup, model directory picker, isolated CPU worker installation via uv, explicit Whisper downloads, Windows NSIS install and macOS app startup checks with synthetic recovery, queue graph, live per-track lag and timings, CPU/RAM by role, system GPU and per-meeting timing graphs | Windows GPU hardware validation, signed distribution, clean-machine validation and legacy preference compatibility with real archives |

## Manual release gates

Test with synthetic meetings on actual hardware. Compare time offsets at start and finish. Repeat with microphone permission refused, unplugged devices, suspension, missing models, unreadable inputs, interrupted transcription and a full disk. Confirm permissions, packaging, privacy defaults and offline behavior independently for both systems. Do not infer hardware support from a successful compile.

## Local replay check

With Ollama running and a local model installed, run the following command from the checkout.

    python -m workers.assistant.replay tests/fixtures/meeting-pt.txt --labels tests/fixtures/labels-pt.json --model qwen2.5:0.5b --language Portuguese

For English, remove the -pt suffix from both file names and use English as the language. These tiny synthetic cases check event category and timing only. Inspect text, owner and quote separately. The assistant refines generic topics with explicit English and Portuguese phrasing and keeps short direct questions from timestamped speech. Review all suggestions before relying on them.

New recordings retain the selected source set. Expiry is blocked if a requested track is missing or lacks recognized speech. Earlier recordings and imported files use the available tracks.

### Reproducible assistant benchmark

Run `python -m workers.assistant.benchmark tests/fixtures/bilingual.json --model qwen2.5:0.5b` with the selected model already available locally in Ollama. Six short synthetic meetings cover 24 labeled events. A match requires the same event type, a timestamp within six seconds, and at least one shared word. Each label can match only once. The report separates live results from combined live and final results. All returned quotes must occur literally in the source.

On the development cases, the local 0.5B model with explicit statement recovery matched 20 of 24 labels. It returned 20 suggestions both live and after combining live and final review. The matches included 9 of 12 Portuguese labels and 11 of 12 English labels. The scorer uses one-to-one matches and excludes retired items from both counts. The examples informed the heuristics. These figures measure regression behavior on that small set, not independent accuracy. They do not evaluate speaker attribution, factual interpretation, summarization quality or whether an owner is correct. Include unscripted, consented tests before recommending a model.

## Incoming Teams presentations

Choose a visible Teams window during recording, enable sharing detection and opt into automatic cropping. The app looks for a single shared-content element labeled in English or Portuguese. A local Stop sharing button alone cannot identify incoming slide bounds. Missing, small, ambiguous or nearly full-window regions pause automatic snapshots. The crop stays inside any manual margins. A second check after capture discards changed frames before OCR. This is experimental. Overlays within the shared area can still appear in saved images. Verify with a consented presentation, a presenter change, opening chat, resizing and ending the share on each OS.

## Permissions, OCR recovery and retention

On macOS, open Local diagnostics to check the running application's microphone, screen and Accessibility permissions without requesting access. Recheck after changing settings. Screen recording access alone does not establish system audio permission. Windows shows guidance for desktop microphone settings.

If OCR failed, stop periodic snapshots and retry recognition on the saved image. The operation preserves the timestamp and any figure description. A deleted image cannot be restored by a late OCR response.

The expired audio confirmation checks the meeting ID and displayed deadline again. A malformed deadline requires an explicit replacement. Invalid saved model preferences block expiry deletion. A changed deadline or pending review requires refreshing before another attempt.

## Recorder settings migration

In Local diagnostics, choose Import Recorder settings and select a JSON file up to 256 KiB. Review the local preview before applying. Supported fields include the speech language (auto, pt, en), display zone, turn limit, speech probability and duration controls, previous-text conditioning, voice similarity, microphone copy detection, input and system capture defaults and macOS voice processing. A pinned microphone takes precedence over macOS voice processing. The import never starts recording. Similarity and silence controls may behave differently with different models. Review the thresholds on a test meeting.

Unrecognized fields, secrets, server addresses, paths, model choices, screen capture, device identifiers and deletion policy are skipped. The file is read in the desktop view, never copied into a meeting or sent to a model. Existing settings are unchanged until confirmation.

## Device and media regression checks

Run `cargo test --release -p platform two_hour_device -- --ignored --nocapture` to simulate two hours in each clock direction at ±400 ppm with a rate change every ten minutes (16, 44.1 and 48 kHz). The test measures frames before stop padding. The first Mac run ended 1,520 and 1,519 frames from the reference clock, about 32 ms per track at 48 kHz. The simulation does not exercise physical device routing.

Run `cargo test -p openvoxis compact_import_preview -- --ignored` with FFmpeg installed to encode synthetic audio to M4A, render a one-second preview and verify selective deletion. The CPU tests separately exercise compressed audio, language sampling and nested speaker reads. A WAV option remains available for uncompressed imports. Capture and legacy imports use WAV.

The desktop smoke test uses simulated audio elements. It starts linked playback, corrects skew, jumps beyond a shorter source and pauses the remaining track. Validate native codecs and permission prompts on both operating systems before a stable release.

## Assistant checks

Replay uses a 30-second minimum, a 10-second pause or a change of speaker, and a 90-second maximum for live batches, followed by a final review. It flushes the last partial batch at the end of input. The simulated clock excludes model processing time and transcription backlog. The desktop test covers backpressure separately. Lookup, answer and review progress messages contain stage and counts. Recent chat provides context only, and notes, agenda entries, screen text and speech have distinct citation sources.


## Native playback and interruption

Desktop CI builds a second executable on disposable macOS and Windows runners. A test-only frontend driver opens a synthetic meeting, stops an outstanding loopback HTTP review and verifies the worker disconnects. The original review plan must remain pending. The driver plays two silent tracks, checks the clocks, pauses, seeks beyond the shorter track and checks the highlighted utterance. Both WAV and AAC in M4A use the desktop asset protocol. No audio input, system output recording or credentials are required. The test build has a separate application identifier. The driver is excluded from preview packages.

### Sentence evidence and bilingual regression

Run both replays against an installed local Ollama model from the project root.

```sh
python -m workers.assistant.benchmark tests/fixtures/bilingual.json --model qwen2.5:0.5b
python -m workers.assistant.benchmark tests/fixtures/mixed-turns.json --model qwen2.5:0.5b
```

The first set has six synthetic meetings and 24 labeled events. The second has six meetings and 16 events, including two meetings with no expected events. The latter exercises multiple sentences in a speaker turn, refusals and conditional offers. Replays count each matching citation once per kind and use the parent turn's timestamp. The local model and deterministic checks work together. Both sets informed development, so scores measure regression only. Performance on new voices, uncertain punctuation, accents and long unscripted meetings remains unmeasured by these fixtures. Review offers and inferred assignments before acting on them.
