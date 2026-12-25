# Capture verification

CPAL supplies Core Audio process taps on macOS and WASAPI loopback on Windows. On macOS 14.2 and later a duplex default output uses a native mono system mix across applications and outputs, including when voice processing creates a duplex route. It does not open a second microphone. Voice processing selects the minimum available attenuation of other sounds. Transient buffer overruns raise a meter warning without reopening a healthy stream. Device failures still trigger reconnection. Each selected source opens a separate bounded queue and writer. Files share a monotonic time origin. The current resampler repeats or drops samples and inserts silence for gaps over 100 ms. It applies bounded drift correction as described below.

Use synthetic speech or consented test audio only. For each installed OS build record OS, device, sample rate, permissions and observed offset.

1. Start with neither source selected. Confirm no device access or WAV file.
2. Test each source alone, then both. Confirm two independently playable WAV files, levels, and persisted notes after reopening.
3. Deny access. Confirm that an error is visible and no false active state persists. Check the first and last pulses in a one-hour recording.
4. Disconnect the default microphone, change the output and suspend the computer. Record gaps or device errors. Verify retry after a stream error and the visible reconnection notice. CPAL streams check the device ID, rate, sample format and channel count every two seconds. Two matching observations of a new configuration trigger reconnection. A pinned microphone is never replaced by a different default during this check. Failed probes alone do not trigger reconnection. Native macOS voice processing and duplex taps use their own device handling.
5. Interrupt capture and verify the last checkpoint plays after reopening. Test failed reprocessing against an existing transcript.

These steps require hardware. Passing CI alone does not qualify a release.

## Offline test

After installing the optional CPU extras, run `uv run --locked --all-packages --extra cpu python workers/transcription/test_audio.py`. This decodes a one-second, 48 kHz synthetic WAV through the real faster-whisper codec without fetching weights. The PyAV version is constrained because newer releases removed a keyword the decoder passes to av.open.

For an end-to-end smoke test, pass a local CTranslate2 model directory and a synthetic speech file to `workers/transcription/transcribe.py` using the same Python environment. Verify that each timestamp, source label and spoken phrase is present. Do not commit weights, audio or logs.

## Clock drift

The writer compares block onset with the shared monotonic clock, ignores 15 ms of jitter and limits ongoing correction to 500 ppm. A missing interval over 100 ms is still filled with silence. The regression test simulates both directions at 400 ppm over two minutes, switching between 16 and 44.1 kHz. A separate one-hour synthetic writer check at 100 ppm with 16, 44.1 and 48 kHz segments ended within 20 ms of the reference in each direction. Physical devices, callback stalls and suspension still need independent checks.

## Multiple speakers across meetings

With the CPU and voices extras installed, prepare six consented or synthetic mono PCM16 WAV files at 48 kHz. Name them `0-0.wav`, `1-0.wav`, `2-0.wav`, `0-1.wav`, `1-1.wav` and `2-1.wav`. The first number identifies the speaker and the second identifies the take. Use different sentences for each take, each lasting 5 to 11 seconds. Keep clips outside source control.

Run `python tests/voice_replay.py CLIPS_DIR WHISPER_DIR VOICE_MODELS_DIR` with Portuguese speech or add `--language en` for English. The test mixes two tracks with overlapping speech, passes the first meeting's profile vectors to the second and checks the number and order of identities. It never reads the desktop voice library. This small regression does not establish accuracy for a shared microphone, acoustic echo or a population of real participants.

## Optional microphone copy check

The live worker prioritizes the system track when the copy check is enabled. It waits at most 0.8 seconds between checks for a matching system buffer before choosing normal decoding. The system interval must have yielded words. The check compares the entire aligned buffer after a single gain adjustment and falls back to decoding if the residual exceeds the peak or relative energy limits. Time-shifted, reverberant and overlapping audio will generally still be decoded. This deliberately favors preserving speech. Neither the native writers nor final transcription skip audio based on this decision.

## Long recordings and batch imports

Final transcription reads mono PCM16 at 48 kHz. Above five minutes, one continuous PyAV resampler fills a reusable five-minute float32 buffer at 16 kHz. The worker consumes each part before reusing the buffer. The worker chooses a low-energy 400 ms interval in the last 20 seconds of each part and cuts at its midpoint. Each resampled sample belongs to exactly one part. Continuous speech can still straddle a cut. The language decision remains per track, and speaker extraction and progress use absolute track times. Decoder input is bounded but the result list and speaker metadata still grow with meeting length.

Batch import displays the current filename and position. Cancel stops an active FFmpeg conversion and skips remaining files. Metadata and screenshot processing may finish its current step before stopping. Completed meetings stay in the library. Failed attempts clean up their own newly created directories. Original files are never converted in place.
