"""Test the real Tauri media protocol, webview and cancellation with synthetic local data."""
import json
import os
from pathlib import Path
import shutil
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import uuid
import wave
from contextlib import closing
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from preview_startup import launch


KEY = "91d993ce-571b-4383-813a-c408112e1737"


def build(root, identifier):
    # Keep the frontend beside src-tauri. Windows runners may use a different
    # drive for RUNNER_TEMP. Supply the same relative path as desktop builds.
    with tempfile.TemporaryDirectory(dir="apps/desktop") as staging:
        frontend = Path(staging).resolve() / "frontend"
        shutil.copytree("apps/desktop/dist", frontend)
        entry, = (frontend / "assets").glob("index-*.js")
        driver = Path("tests/native_playback.js").read_text(encoding="utf8")
        with entry.open("a", encoding="utf8") as script:
            script.write("\n;(()=>{\n"+driver+"\n})();\n")
        config = root / "test.json"
        config.write_text(json.dumps({"identifier": identifier,
            "build": {"frontendDist": "../"+frontend.parent.name+"/frontend",
                      "beforeBuildCommand": ""}}), encoding="utf8")
        bundle = "nsis" if sys.platform == "win32" else "app"
        subprocess.run([shutil.which("pnpm"), "--filter", "@openvoxis/desktop", "tauri", "build",
                        "--bundles", bundle, "--config", str(config)], check=True)
    if sys.platform == "win32":
        installer, = Path("target/release/bundle/nsis").glob("*.exe")
        target = root / "OpenVoxis"
        subprocess.run([str(installer.resolve()), "/S", f"/D={target}"], check=True, timeout=150)
        return target / "openvoxis.exe"
    return Path("target/release/bundle/macos/OpenVoxis.app/Contents/MacOS/openvoxis").resolve()


def make_tracks(folder, compact):
    folder.mkdir(parents=True)
    for name, duration in [("mic", 5), ("system", 40)]:
        if name == "system" and compact:
            import av
            import numpy as np
            with av.open(str(folder/"system.m4a"), "w", format="mp4") as container:
                audio = container.add_stream("aac", rate=48000)
                audio.layout = "mono"
                for _ in range(duration):
                    frame = av.AudioFrame.from_ndarray(np.zeros((1,48000),dtype="int16"),format="s16",layout="mono")
                    frame.sample_rate = 48000
                    for packet in audio.encode(frame):
                        container.mux(packet)
                for packet in audio.encode(None):
                    container.mux(packet)
        else:
            with wave.open(str(folder/(name+".wav")), "wb") as stream:
                stream.setparams((1,2,48000,0,"NONE","NONE"))
                stream.writeframes(bytes(96000*duration))


def verify(binary, db, env, compact):
    plan=dict(items=[],chat=[],agenda="",glossary="",background=True,reviewModel="fixture")
    with closing(sqlite3.connect(db)) as conn, conn:
        conn.execute("INSERT INTO demos VALUES(?,1,40000,'completed')",(KEY,))
        conn.execute("INSERT INTO details(id,title,transcript) VALUES(?,?,?)",
                     (KEY,"OV synthetic QA","[00:00] mic: Starting\n[00:08] system: Running"))
        conn.execute("INSERT INTO extras VALUES(?,'assistant',?)",(KEY,json.dumps(plan)))
    make_tracks(db.parent/"meetings"/KEY,compact)
    disconnected = threading.Event()

    class Fixture(BaseHTTPRequestHandler):
        def do_POST(self):
            self.rfile.read(int(self.headers["Content-Length"]))
            with closing(sqlite3.connect(db)) as conn, conn:
                conn.execute("INSERT OR REPLACE INTO extras VALUES(?,'waiting','yes')",(KEY,))
            self.connection.settimeout(15)
            try:
                if not self.connection.recv(1):
                    disconnected.set()
            except (ConnectionResetError, ConnectionAbortedError):
                disconnected.set()
            except socket.timeout:
                pass

    def read(key):
        with closing(sqlite3.connect(db)) as conn:
            row=conn.execute("SELECT value FROM extras WHERE id=? AND key=?",(KEY,key)).fetchone()
        return json.loads(row[0]) if row and key in ("probe","assistant") else row

    def ready():
        result=read("probe")
        if result and result.get("error"):
            raise RuntimeError(f"Native webview failure {result}, disconnected={disconnected.is_set()}")
        return result is not None and disconnected.is_set()

    with ThreadingHTTPServer(("127.0.0.1",0),Fixture) as server:
        thread=threading.Thread(target=server.serve_forever,daemon=True)
        thread.start()
        try:
            config=dict(env,OPENVOXIS_OLLAMA_PORT=str(server.server_port),OPENVOXIS_PYTHON=sys.executable)
            try:
                launch(binary,db,config,ready)
            except RuntimeError:
                print("Fixture contacted",bool(read("waiting")), "worker disconnected",disconnected.is_set(),
                      "playback",read("probe"),"stage",read("stage"),flush=True)
                raise
        finally:
            server.shutdown()
            thread.join()
    result=read("probe")
    if result.get("error") or read("assistant")!=plan:
        raise RuntimeError(f"Playback or review cancellation failed {result}")
    print("M4A" if compact else "WAV", result, "cancelled review preserved")


def main():
    if os.getenv("RUNNER_ENVIRONMENT") != "github-hosted" or os.getenv("GITHUB_ACTIONS") != "true":
        raise RuntimeError("Use a disposable GitHub-hosted runner")
    with tempfile.TemporaryDirectory(dir=os.environ["RUNNER_TEMP"]) as folder:
        identifier="io.github.educosta85.qa"+uuid.uuid4().hex[:6]
        binary=build(Path(folder),identifier)
        base=Path(os.environ["APPDATA"]) if sys.platform=="win32" else Path.home()/"Library/Application Support"
        db=base/identifier/"demo.sqlite"
        if db.parent.exists():
            raise RuntimeError("Expected an unused profile")
        env=dict(os.environ)
        launch(binary,db,env)
        print("Isolated profile ready", flush=True)
        verify(binary,db,env,False)
        # Leave the webview cache in place. Only retire our synthetic meeting.
        with closing(sqlite3.connect(db)) as conn, conn:
            conn.execute("PRAGMA foreign_keys=ON")
            conn.execute("DELETE FROM demos WHERE id=?", (KEY,))
        (db.parent/"meetings"/KEY).rename(db.parent/"meetings"/"finished-wav-fixture")
        verify(binary,db,env,True)


if __name__=="__main__":
    main()
