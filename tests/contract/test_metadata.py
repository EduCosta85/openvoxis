import json
import unittest
from unittest.mock import patch
from workers.assistant.metadata import metadata


class Metadata(unittest.TestCase):
    def test_limits_output_and_removes_duplicates(self):
        data=dict(provider="ollama",model="local",transcript="meeting")
        result=metadata(data,lambda *_:dict(title="Hello\nworld",tags=["demo","demo"," ",None]))
        self.assertEqual(result,dict(title="Hello world",tags=["demo"]))

    @patch.dict("os.environ",OPENVOXIS_METADATA_KEY="fixture",OPENVOXIS_METADATA_PORT="5555")
    @patch("workers.assistant.metadata.http.client.HTTPConnection")
    def test_credentials_bound_to_port(self,client):
        response=client.return_value.getresponse.return_value
        response.status=200
        response.read.return_value=json.dumps({"choices":[{"message":{"content":'{"title":"Example"}'}}]}).encode()
        for port in (5556,5555):
            metadata(dict(provider="compatible",port=port,model="demo",transcript="test"),None)
            self.assertEqual("Authorization" in client.return_value.request.call_args.args[3],port==5555)
            self.assertEqual(client.call_args.args[0],"127.0.0.1")

    def test_bundled_worker_against_loopback(self):
        from http.server import BaseHTTPRequestHandler, HTTPServer
        import os
        from pathlib import Path
        import subprocess
        import sys
        import threading
        root = Path(__file__).resolve().parents[2]
        src = "\n".join((root/file).read_text(encoding="utf8") for file in (
            "connectors/search.py", "workers/assistant/metadata.py", "workers/assistant/local.py"))
        calls = []

        class Service(BaseHTTPRequestHandler):
            def respond(self, value):
                self.send_response(200)
                self.end_headers()
                self.wfile.write(json.dumps(value).encode())

            def do_GET(self):
                calls.append((self.path, self.headers.get("Content-Length")))
                self.respond({"data":[{"id":"fixture"}]})

            def do_POST(self):
                calls.append((self.path, json.loads(self.rfile.read(int(self.headers["Content-Length"])))))
                output = {"title":"Planejamento","tags":["Revisão","Produto"]}
                self.respond({"choices":[{"message":{"content":json.dumps(output)}}]})

            def log_message(self, *args):
                pass

        with HTTPServer(("127.0.0.1",0),Service) as service:
            thread=threading.Thread(target=service.serve_forever,daemon=True)
            thread.start()
            try:
                def invoke(listing):
                    data=dict(metadata=True,provider="compatible",port=service.server_port,pt=True,
                              model="fixture",listModels=listing,transcript="Revisão do produto")
                    env={**os.environ, "OPENVOXIS_METADATA_KEY":""}
                    bundle = src.encode()
                    loader = f"import sys; exec(compile(sys.stdin.buffer.read({len(bundle)}), '<assistant>', 'exec'))"
                    return json.loads(subprocess.check_output([sys.executable,"-I","-X","utf8","-c",loader],
                        input=bundle+json.dumps(data).encode(),timeout=12,env=env))
                self.assertEqual(invoke(True),["fixture"])
                self.assertEqual(invoke(False)["tags"],["Revisão","Produto"])
                self.assertEqual(calls[0],("/v1/models",None))
                self.assertEqual(calls[1][0],"/v1/chat/completions")
                self.assertIn("Portuguese",calls[1][1]["messages"][0]["content"])
            finally:
                service.shutdown()
                thread.join()
