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

    def test_final_review_adds_new_evidence(self):
        def generate(data):
            if "start" in data["transcript"] and "finish" in data["transcript"]:
                return {"items":[dict(kind="decision",text="finish",quote="finish")]}
            return {"items":[]}
        found=replay("[00:00] start\n[02:00] finish","fake","en",0,generate)
        self.assertEqual([(x["at"],x["phase"]) for x in found],[(120,"final")])

    def test_evaluation_ignores_dismissed_and_requires_words(self):
        item=dict(kind="topic",text="agenda",at=0)
        self.assertEqual(evaluate([dict(item,hidden=True),dict(item,superseded=True)],[item])["matches"],0)
        self.assertEqual(evaluate([dict(item,text="unrelated")],[item])["matches"],0)
