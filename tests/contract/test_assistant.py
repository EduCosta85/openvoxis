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
