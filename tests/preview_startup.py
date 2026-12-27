"""Exercise the packaged binary on a disposable GitHub-hosted desktop runner only."""
import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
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


def launch(executable, db, env=None, ready=None):
    process = subprocess.Popen([str(executable)], cwd=executable.parent, env=env)
    try:
        deadline = time.monotonic() + 45
        while time.monotonic() < deadline and not db.is_file() and process.poll() is None:
            time.sleep(0.25)
        if ready is None:
            time.sleep(5)
        else:
            while time.monotonic() < deadline and process.poll() is None:
                if ready():
                    break
                time.sleep(0.25)
            else:
                raise RuntimeError("Packaged background review did not advance")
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


def check_review(binary, db, env):
    """Exercise the installed UI, IPC, Python worker and restart path with a local fixture."""
    request_seen = threading.Event()
    allow_answer = threading.Event()
    attempts = []
    key = str(uuid.uuid4())
    text = "I will send the agenda."
    plan = dict(agenda="Demo", glossary="", items=[], chat=[], background=True,
                reviewModel="fixture", cards=[
                    dict(title="Note", body="Retained context", collectionOnly=True),
                    dict(title="Other", body="Retired context", collectionOnly=False, dismissed=True)])
    with closing(sqlite3.connect(db)) as conn, conn:
        conn.execute("INSERT INTO demos(id,started,state) VALUES(?,1,'completed')", (key,))
        conn.execute("INSERT INTO details(id,transcript) VALUES(?,?)", (key, "[00:00] mic: "+text))
        conn.execute("INSERT INTO extras VALUES(?,'assistant',?)", (key, json.dumps(plan)))

    def saved():
        with closing(sqlite3.connect(db)) as conn:
            row = conn.execute("SELECT value FROM extras WHERE id=? AND key='assistant'", (key,)).fetchone()
        return json.loads(row[0])

    class Service(BaseHTTPRequestHandler):
        def do_POST(self):
            request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            if self.path == "/api/show":
                result = {"capabilities":["completion"]}
            elif self.path == "/api/generate":
                prompt = request["prompt"]
                attempts.append(text in prompt and "Retained context" in prompt and "Retired context" not in prompt)
                request_seen.set()
                if not allow_answer.is_set():
                    self.send_error(503)
                    return
                result = {"response":json.dumps({"items":[dict(kind="task", owner="mic", text=text, quote=text)]})}
            else:
                self.send_error(404)
                return
            payload = json.dumps(result).encode()
            self.send_response(200)
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)

        def log_message(self, *args):
            pass

    with ThreadingHTTPServer(("127.0.0.1",0),Service) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        config = dict(env, OPENVOXIS_OLLAMA_PORT=str(server.server_port), OPENVOXIS_PYTHON=sys.executable)
        try:
            launch(binary, db, config, request_seen.is_set)
            if saved() != plan:
                raise RuntimeError("An unavailable service changed the saved plan")
            allow_answer.set()
            launch(binary, db, config, lambda: not saved().get("reviewModel"))
        finally:
            server.shutdown()
            thread.join()
    state = saved()
    items = state["items"]
    if len(attempts)<2 or not all(attempts) or state.get("background") or state.get("cards") != plan["cards"]:
        raise RuntimeError("Review context or pending state changed incorrectly")
    if len(items)!=1 or items[0]["owner"] or items[0]["text"]!=text or items[0]["kind"]!="task":
        raise RuntimeError("Incorrect task after restart")
    print("Packaged review recovered with one supported task and active cards only")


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
    check_review(binary, db, os.environ)
    print("Packaged app started twice and recovered synthetic media without enqueuing it")


if __name__ == "__main__":
    main()
