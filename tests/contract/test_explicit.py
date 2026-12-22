import unittest
from workers.assistant.local import explicit_kind, respond, schema


class ExplicitEvidence(unittest.TestCase):
    def test_topic_refinement(self):
        self.assertEqual(explicit_kind("Alex: We agreed to launch."), "decision")
        self.assertEqual(explicit_kind("[02:03] A: Eu vou enviar os dados."), "task")
        self.assertEqual(explicit_kind("I’ll share it."), "task")
        for line in ("We never agreed to launch.", "Eu não vou enviar.", "I will be late."):
            self.assertEqual(explicit_kind(line), "topic")

    def test_question_from_speech_only(self):
        data = dict(model="test", language="English", transcript="[00:00] A: What next?", notes="Any concerns?")
        out = respond(data, lambda *_: {})
        self.assertEqual([i["quote"] for i in out["items"]], ["A: What next?"])
        generated = respond(data, lambda *_: {"items":[dict(kind="question", text="Next?", quote="What next?")]})
        self.assertEqual(generated["items"][0]["quote"], out["items"][0]["quote"])
        data["question"] = "What next?"
        self.assertFalse(respond(data, lambda *_: {})["items"])

    def test_metadata_shape(self):
        self.assertEqual(set(schema(False, True)["required"]), {"title","tags"})
