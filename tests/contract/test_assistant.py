import unittest

from workers.assistant.local import respond, verified


class Evidence(unittest.TestCase):
    def test_support_and_deduplication(self):
        item = {"text": "Release", "kind": "task", "quote": "publish"}
        self.assertEqual(len(list(verified([item, item, dict(item, quote="no")], "publish now"))), 1)

    def test_unsupported_answer_is_not_shown(self):
        data = dict(model="fake", transcript="hello", question="Who?", language="en")
        result = respond(data, lambda *_: {"answer": "Ben", "quote": "Ben"})
        self.assertEqual(result["answers"], [])

    def test_selected_document_evidence_keeps_source(self):
        data = dict(model="fake", transcript="meeting", question="Release schedule?", language="en",
                    sources=[("notes.md", "Release in March")])
        result = respond(data, lambda *_: {"answer": "March", "quote": "Release in March"})
        self.assertEqual(result["answers"][0]["source"], "notes.md")

    def test_missing_quote_requires_verbatim_answer(self):
        data = dict(model="fake", transcript="[00:01] Ship on Monday", question="When?", language="en")
        yes = respond(data, lambda *_: {"answer": "Monday", "quote": ""})
        no = respond(data, lambda *_: {"answer": "Friday", "quote": ""})
        self.assertEqual(yes["answers"][0]["quote"], data["transcript"])
        self.assertEqual(no["answers"], [])
