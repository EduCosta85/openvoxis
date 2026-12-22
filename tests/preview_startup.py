"""Exercise the packaged binary on a disposable GitHub-hosted desktop runner only."""
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import time
import uuid
import wave
from contextlib import closing


def prepare(root):
    if sys.platform == "win32":
        target = root / "OpenVoxis"
        installer = Path("preview/OpenVoxis-Windows.exe").resolve()
        subprocess.run([str(installer), "/S", f"/D={target}"], check=True, timeout=150)
        return target / "openvoxis.exe"
    subprocess.run(["ditto", "-x", "-k", "preview/OpenVoxis-macOS.zip", str(root)], check=True)
    bundle = root / "OpenVoxis.app"
    subprocess.run(["codesign", "--verify", "--strict", "--deep", str(bundle)], check=True)
    return bundle / "Contents/MacOS/openvoxis"


def launch(executable, db):
    process = subprocess.Popen([str(executable)], cwd=executable.parent)
    try:
        deadline = time.monotonic() + 45
        while time.monotonic() < deadline and not db.is_file() and process.poll() is None:
            time.sleep(0.25)
        time.sleep(5)
        if process.poll() is not None or not db.is_file():
            raise RuntimeError(f"Application startup failed, exit={process.poll()}")
    finally:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=8)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()


def main():
    if os.getenv("GITHUB_ACTIONS") != "true" or os.getenv("RUNNER_ENVIRONMENT") != "github-hosted":
        raise RuntimeError("Requires a clean GitHub-hosted runner")
    appdata = Path(os.environ["APPDATA"]) if sys.platform == "win32" else Path.home() / "Library/Application Support"
    data = appdata / "io.github.educosta85.openvoxis"
    if data.exists() or data.is_symlink():
        raise RuntimeError("Expected a fresh application profile")
    root = Path(tempfile.mkdtemp(dir=os.environ["RUNNER_TEMP"]))
    binary = prepare(root)
    db = data / "demo.sqlite"
    launch(binary, db)
    key = str(uuid.uuid4())
    audio = data / "meetings" / key / "mic.wav"
    audio.parent.mkdir(parents=True)
    with wave.open(str(audio), "wb") as stream:
        stream.setparams((1, 2, 48000, 0, "NONE", "NONE"))
        stream.writeframes(b"")
    with audio.open("ab") as stream:
        stream.write(bytes(96000))
    with closing(sqlite3.connect(db)) as conn, conn:
        if conn.execute("SELECT count(*) FROM demos").fetchone()[0]:
            raise RuntimeError("Unexpected recording on first launch")
        conn.execute("INSERT INTO demos(id,started,state) VALUES(?,0,'running')", (key,))
        conn.execute("INSERT INTO extras VALUES(?,'expected_tracks','mic')", (key,))
    launch(binary, db)
    with closing(sqlite3.connect(db)) as conn:
        row = conn.execute("SELECT state,duration FROM demos WHERE id=?", (key,)).fetchone()
        if row != ("interrupted", 1000) or conn.execute("SELECT count(*) FROM queue").fetchone()[0]:
            raise RuntimeError("Interrupted manual capture was not safely recovered")
    with wave.open(str(audio), "rb") as stream:
        if stream.getnframes() != 48000:
            raise RuntimeError("Audio header not repaired")
    print("Packaged app started twice and recovered synthetic media without enqueuing it")


if __name__ == "__main__":
    main()
