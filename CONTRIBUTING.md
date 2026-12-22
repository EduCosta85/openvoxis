# Contributing

Start with the [architecture](docs/architecture.md). Please use issues for design feedback and reproducible bug reports and submit focused pull requests with tests. Contributions are provided under Apache-2.0. Include OS, tool versions, steps, expected and observed behavior. Use synthetic examples only. Keep reports respectful and focused on the work.

Run these checks after installing dependencies from the README.

~~~sh
pnpm build
cargo fmt --all --check
cargo test --workspace --locked
uv run --locked python -m unittest discover -s tests/contract
~~~

For protocol changes, add both valid and invalid fixtures and test them in Rust and Python. Include both English and Brazilian Portuguese strings for UI changes.

### Evaluate an assistant change

Use a local Ollama model that supports text generation. The synthetic example contains a decision, a task and a question. Replace MODEL with the installed name.

~~~sh
uv run --locked python -m workers.assistant.replay tests/fixtures/meeting.txt --model MODEL --labels tests/fixtures/labels.json --speed 0
~~~

The replay groups timestamped lines into minute windows. Speed zero skips delays. Each expected item may match once, with the same type, within a minute, and either shared vocabulary or a gap of at most ten seconds. Report precision, recall, model name and language together. Never publish real transcripts.

After updating CPU dependencies, regenerate the packaged lock subset from the root with `uv export --locked --package openvoxis-transcription --extra cpu --no-emit-workspace --no-header --no-annotate > workers/transcription/cpu-requirements.txt` in a UTF-8 shell. Run `cargo test -p openvoxis --locked managed_runtime_smoke -- --ignored` to verify a clean installation in a temporary directory. This test requires uv and can download Python and packages.

### Desktop smoke tests

After a frozen pnpm install, run `pnpm build` followed by `pnpm test:desktop`. The tests run the production UI in jsdom with a simulated in-memory Tauri bridge. They exercise agenda preparation and coverage, turn copying, HTML export options, invalid configuration recovery and queue cancellation. They do not request device permissions, open your recordings or validate native window behavior. See [the preview checklist](docs/preview.md) for device tests.
