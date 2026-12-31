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

    def test_matching_can_reassign_a_flexible_suggestion(self):
        labels = [dict(kind="task", at=10, text="release"), dict(kind="task", at=14, text="notes")]
        both = dict(kind="task", at=11, text="release notes")
        for order in ([both, labels[0]], [labels[0], both]):
            self.assertEqual(evaluate(order, labels, window=6)["matches"], 2)
            self.assertEqual(evaluate(order, labels, window=2)["matches"], 1)

    def test_benchmark_excludes_retired_items_from_totals(self):
        from workers.assistant.benchmark import benchmark
        item = dict(kind="task", at=0, text="Ship", quote="Ship", phase="live")
        cases = [dict(language="English", transcript="[00:00] A: Ship",
                      labels=[item, dict(item, dismissed=True)])]
        result = benchmark(cases, "fixture", lambda *_: [item, dict(item, replaced=True, quote="obsolete")])
        for score in result.values():
            self.assertEqual((score["matched"],score["expected"],score["returned"]), (1,1,1))

    def test_live_batches_follow_pause_speaker_change_and_maximum(self):
        batches = []
        def generate(data):
            batches.append(data["transcript"].splitlines())
            return {"items":[]}
        lines = ["[00:00] A: start","[00:31] B: after pause",
                 "[00:39] B: two","[00:47] B: three","[00:55] B: four",
                 "[01:02] C: switch","[01:03] C: next"]
        replay("\n".join(lines), "fixture", "en", 0, generate)
        self.assertEqual(batches, [lines[:1], lines[1:6], lines[6:], lines])
        batches.clear()
        lines = [f"[{s//60:02}:{s%60:02}] A: continuing" for s in range(0, 96, 5)]
        replay("\n".join(lines), "fixture", "en", 0, generate)
        self.assertEqual(batches, [lines[:18], lines[18:], lines])

    def test_unrelated_tasks_do_not_match_on_shared_articles_or_pronouns(self):
        for first, second in [("I will send the budget", "I will test the build"),
                              ("Eu vou revisar o contrato", "Eu vou preparar o almoço")]:
            item = dict(kind="task", at=8, text=first)
            self.assertEqual(evaluate([item],[dict(item,text=second)])["matches"],0)

    def test_each_category_has_its_own_false_positives_and_omissions(self):
        from workers.assistant.benchmark import benchmark
        a = dict(kind="task",at=0,text="ship",quote="ship",phase="live")
        b = dict(a,kind="decision",text="wait",quote="wait")
        cases = [dict(transcript="ship or wait",language="English",labels=[a,dict(b,kind="question")])]
        scores = benchmark(cases,"fixture",lambda *_:[a,b],by_kind=True)
        self.assertEqual(scores["all/live/task"]["matched"],1)
        self.assertEqual(scores["all/live/decision"]["precision"],0)
        self.assertEqual(scores["all/live/question"]["recall"],0)
        self.assertEqual(scores["all/live"]["precision"],0.5)
