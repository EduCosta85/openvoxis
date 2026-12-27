import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from connectors.search import git_search, mcp_search, safe_file


class Search(unittest.TestCase):
    def test_git_reads_only_safe_index(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            subprocess.run(["git", "init", "-q", tmp], check=True)
            (root / "public.md").write_text("deployment process\npassword deployment", encoding="utf8")
            (root / "secrets.md").write_text("deployment secrets", encoding="utf8")
            subprocess.run(["git", "-C", tmp, "add", "."], check=True)
            (root / "public.md").write_text("unstaged deployment", encoding="utf8")
            (root / "untracked.md").write_text("deployment plan", encoding="utf8")
            self.assertEqual(git_search(root, "Deployment?"), [(root.name+"/public.md:1", "deployment process")])
            self.assertFalse(safe_file(".env/config.py"))
            self.assertFalse(safe_file("keys/test.pem"))

    @patch("connectors.search.http.client.HTTPConnection")
    def test_unannotated_tool_is_rejected(self, http):
        response = http.return_value.getresponse.return_value
        response.status = 200
        response.getheader.return_value = ""
        response.read.side_effect = [b'{"id":1,"result":{"protocolVersion":"2025-06-18"}}', b'',
                                     b'{"id":2,"result":{"tools":[{"name":"search"}]}}']
        with self.assertRaisesRegex(ValueError, "read-only"):
            mcp_search(4321, "test")
        self.assertEqual(http.return_value.request.call_count, 3)

    @patch("connectors.search.http.client.HTTPConnection")
    def test_mcp_forwards_only_query(self, http):
        response = http.return_value.getresponse.return_value
        response.status = 200
        response.getheader.return_value = ""
        tool = {"name":"search","annotations":{"readOnlyHint":True},"inputSchema":{"properties":{"query":{}}}}
        response.read.side_effect = [b'{"id":1,"result":{"protocolVersion":"2025-06-18"}}', b'',
            json.dumps({"id":2,"result":{"tools":[tool]}}).encode(),
            b'{"id":3,"result":{"content":[{"type":"text","text":"ship now"}]}}']
        self.assertEqual(mcp_search(4321, "ship"),[("MCP · search #1","ship now")])
        payload = json.loads(http.return_value.request.call_args.args[2])
        self.assertEqual(payload["params"]["arguments"], {"query":"ship"})

    @patch("connectors.search.mcp_search", side_effect=TimeoutError)
    @patch.dict("os.environ", OPENVOXIS_MCP_PORT="4321")
    def test_failure_preserves_other_sources(self, search):
        from connectors.search import attach_sources
        data = dict(mcp=True, sources=[("Reference", "text")])
        self.assertFalse(attach_sources(data)["failed"])
        search.assert_not_called()
        data["question"] = "test"
        self.assertEqual(attach_sources(data)["failed"], ["MCP"])
        self.assertEqual(data["sources"], [("Reference", "text")])

    def test_local_stdio_categories_are_isolated(self):
        from connectors.search import attach_sources
        import sys
        script = """
import sys, json, os
assert "OPENVOXIS_METADATA_KEY" not in os.environ
for line in sys.stdin:
    request=json.loads(line)
    if 'id' not in request: continue
    method=request["method"]
    result={}
    if method=="tools/list":
        result={"tools":[{"name":key,"annotations":{"readOnlyHint":key!="search_events"},
               "inputSchema":{"properties":{"query":{}}}} for key in ("search_cards","search_events")]}
    if method=="tools/call":
        assert request["params"]=={"name":"search_cards","arguments":{"query":"Release date?"}}
        result={"content":[{"type":"text","text":"Release date Friday"}]}
    print(json.dumps({"id":request["id"],"result":result}),flush=True)
"""
        with patch.dict("os.environ", OPENVOXIS_MCP_STDIO=json.dumps([sys.executable,"-I","-c",script]),
                        OPENVOXIS_METADATA_KEY="private"):
            data=dict(question="Release date?",transcript="Private meeting",categories=["cards","events","documents"])
            result=attach_sources(data)
            self.assertEqual(result["counts"],{"MCP · cards":1})
            self.assertEqual(result["failed"],["MCP · documents","MCP · events"])
            self.assertEqual(data["sources"][0][1],"Release date Friday")

    @patch("connectors.search.subprocess.Popen")
    def test_no_automatic_stdio_search(self, popen):
        from connectors.search import attach_sources
        attach_sources(dict(categories=["events"],transcript="meeting"))
        popen.assert_not_called()

    @patch("connectors.search.stdio_search")
    def test_explicit_context_lookup_is_scoped(self, search):
        from connectors.search import lookup_context
        search.return_value = ([("result","selected")], {}, [])
        result = lookup_context(dict(question="launch",lookup="cards",categories=["events"],
                                     transcript="private",sources=[("ignored","untrusted")]))
        search.assert_called_once_with("launch",["cards"])
        self.assertEqual(result["sources"],[("result","selected")])
        with self.assertRaises(ValueError):
            lookup_context(dict(question="",lookup="cards"))

    @patch.dict("os.environ", {"OPENVOXIS_SECTIONS_PORT":"31415"})
    @patch("connectors.search.http.client.HTTPConnection")
    def test_sections_are_bounded_and_send_only_selected_topic(self, http):
        from connectors.search import lookup_context
        reply = http.return_value.getresponse.return_value
        reply.status=200
        reply.read.return_value=json.dumps({"sections":[None,{"title":"Plan","text":"Release","url":"ignored"}]*12}).encode()
        result=lookup_context(dict(question="topic", lookup="sections", transcript="private",port=123))
        http.assert_called_once_with("127.0.0.1",31415,timeout=6)
        self.assertEqual(json.loads(http.return_value.request.call_args.args[2]),{"query":"topic","limit":8})
        self.assertEqual(result["sources"],[("Plan","Release")]*8)
        reply.status=302
        self.assertEqual(lookup_context(dict(question="topic",lookup="sections"))["failed"],["Sections"])


class AgendaLookup(unittest.TestCase):
    def test_explicit_topics_only_and_partial_failure(self):
        from connectors.search import lookup_topics
        with patch("connectors.search.sections", side_effect=[[("Policy","Details")], OSError(), [("Other","Details")]]) as search:
            result = lookup_topics(dict(lookup="sections", topics=["One","Two","One","Three"],
                                        transcript="private", question="private", agenda="private"))
            self.assertEqual([call.args for call in search.call_args_list], [("One",), ("Two",), ("Three",)])
            self.assertEqual(result["sources"], [("Policy · One","Details")])
            self.assertEqual(result["failed"], ["Sections · Two"])

    def test_bad_batch_rejected_before_first_request(self):
        from connectors.search import lookup_topics
        with patch("connectors.search.sections") as search:
            for topics in ([], ["go"] * 9, ["valid"," "], ["x"*501], "private"):
                with self.assertRaises(ValueError):
                    lookup_topics(dict(lookup="sections", topics=topics))
            search.assert_not_called()
