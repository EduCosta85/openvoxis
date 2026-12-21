import unittest
from workers.assistant.replay import replay, evaluate


class Replay(unittest.TestCase):
    def test_timestamp_is_taken_from_evidence(self):
        def generate(data):
            return {"items": [dict(kind="task", quote="ship Friday", text="Ship")]}
        found = replay("[00:00] A: Hi\n[01:09] B: ship Friday", "fake", "en", 0, generate)
        self.assertEqual(found[0]["at"], 69)

    def test_duplicate_item_does_not_count_twice(self):
        item = dict(kind="task", text="review", at=20)
        result = evaluate([item, item], [item])
        self.assertEqual(result, dict(matches=1, precision=0.5, recall=1))
        self.assertEqual(evaluate([item], [dict(item, at=100)])["matches"], 0)
