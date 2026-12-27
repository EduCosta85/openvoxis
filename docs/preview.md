# OpenVoxis desktop preview

These are developer test packages. The macOS app uses an ad hoc signature and has no notarization. The Windows installer has no publisher signature. A security warning or blocked launch is possible. Follow your device policies. The COMMIT file identifies the source and SHA256SUMS covers the package within this directory.

On macOS 14.2 or newer, use the build matching your processor. Extract the inner ZIP with Archive Utility to preserve the application bundle. On Windows use the matching NSIS installer. For the first check use a synthetic meeting without private content.

1. With both sources disabled, check the simulation timer and stop it.
2. Choose microphone or system audio, grant only the required permissions and verify a short recording and playback. Verify reconnection, mute and a second recording.
3. Install uv and restart the app. Under Local diagnostics install the CPU runtime, then select or download a multilingual Whisper model. Those installation steps need network access. Test live and final text separately.
4. For the assistant use a trusted local Ollama model. For media import use FFmpeg. Optional voice recognition requires the external Python setup and voice models documented in the repository.
5. Check the audio retention date. Recordings and transcripts are stored locally in plaintext. Deleting screenshots preserves extracted text. Deleting audio leaves the transcript and does not erase the voice library.

Report your OS, processor, package commit and reproducible steps without attaching real meeting data or keys. These builds expire from Actions after seven days and are not GitHub releases.

The packaging workflow uses a clean GitHub-hosted runner. It installs the NSIS package on Windows or extracts the ZIP on macOS, starts the packaged application, creates a synthetic interrupted recording with a stale WAV header, restarts the application and checks the recovered duration, header and empty queue. This check runs without meeting content or access to a physical microphone. Device and Teams checks still require interactive testing.

The hosted test also starts a synthetic review against a local HTTP fixture. It checks the saved plan after a simulated service failure, reopens the application, and verifies the completed review, evidence and active meeting cards. It does not download any model.
