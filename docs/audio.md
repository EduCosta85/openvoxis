# Capture verification

CPAL supplies Core Audio process taps on macOS and WASAPI loopback on Windows. The macOS output must be output-only. Each selected source opens a separate bounded queue and writer. Files share a monotonic time origin. The current resampler repeats or drops samples and inserts silence for gaps over 100 ms. It does not correct device drift.

Use synthetic speech or consented test audio only. For each installed OS build record OS, device, sample rate, permissions and observed offset.

1. Start with neither source selected. Confirm no device access or WAV file.
2. Test each source alone, then both. Confirm two independently playable WAV files, levels, and persisted notes after reopening.
3. Deny access. Confirm that an error is visible and no false active state persists. Check the first and last pulses in a one-hour recording.
4. Disconnect the default microphone, change the output and suspend the computer. Record gaps or device errors. Automatic device recovery is pending.
5. Interrupt capture and verify the last checkpoint plays after reopening. Test failed reprocessing against an existing transcript.

These steps require hardware. Passing CI alone does not qualify a release.
