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

    def test_documents_require_opt_in_and_cannot_supply_speech(self):
        prompts = []
        def generate(model, prompt):
            prompts.append(prompt)
            return {"items":[dict(kind="task", text="invented", quote="Private design")]}
        data = dict(model="test", language="English", transcript="Discuss library",
                    sources=[["guide","Private design library"],["other","unrelated"]])
        respond(data,generate)
        self.assertNotIn("Private design",prompts[-1])
        out = respond(dict(data,collectDocuments=True),generate)
        self.assertIn("Private design",prompts[-1])
        self.assertEqual(out["consulted"],["guide"])
        self.assertFalse(out["items"])

    def test_recover_explicit_commitments_but_not_conditional_promises(self):
        transcript = "\n".join([
            "[00:01] mic: Vou enviar o contrato.",
            "[00:02] Jo: We agreed to change the date.",
            "[00:03] Sam: I'll review the logs if the test fails.",
            "[00:04] Sam: Vou testar se der tempo.",
            "[00:05] Jo: We did not agree to change the price.",
            "[00:06] mic: Fico responsável pela ata.",
        ])
        out = respond(dict(model="test",language="Portuguese",transcript=transcript),lambda *_:{})
        self.assertEqual([item["kind"] for item in out["items"]],["task","decision","task"])
        self.assertTrue(all(not item["owner"] and item["quote"] in transcript for item in out["items"]))

    def test_literal_fallback_does_not_duplicate_model_evidence(self):
        quote="We agreed to record the vote."
        generated=dict(kind="decision",text="Record vote",quote=quote)
        result=respond(dict(model="test",language="English",transcript="[00:10] Sam: "+quote),
                       lambda *_:dict(items=[generated]))
        self.assertEqual(len(result["items"]),1)

    def test_bilingual_benchmark_separates_live_and_combined_results(self):
        from workers.assistant.benchmark import benchmark
        from pathlib import Path
        import json
        cases=json.loads((Path(__file__).parents[1]/"fixtures"/"bilingual.json").read_text(encoding="utf8"))
        def run(text,model,language,speed):
            self.assertIn(language,{"Portuguese","English"})
            self.assertEqual(speed,0)
            case=next(c for c in cases if c["transcript"]==text)
            return [dict(label,quote=label["text"],phase="final" if i else "live")
                    for i,label in enumerate(case["labels"])]
        scores=benchmark(cases,"fixture",run)
        self.assertEqual(scores["all/live"]["matched"],6)
        self.assertEqual(scores["all/combined"]["matched"],24)
        self.assertEqual(scores["Portuguese/combined"]["recall"],1)

    def test_crossed_evidence_and_channel_as_owner(self):
        task = "vou enviar o orçamento amanhã de manhã."
        question = "Quem confirma a entrega na sexta-feira?"
        data = dict(model="test", language="Portuguese",
                    transcript=f"[00:00] system: {task}\n[00:05] system: {question}")
        wrong = [dict(kind="question", text=task, quote=question, owner="system"),
                 dict(kind="task", text=question, quote=question, owner="system"),
                 dict(kind="task", text=task, quote=task, owner="system"),
                 dict(kind="topic", text="Entrega", quote="system: "+question)]
        result = respond(data, lambda *_: {"items":wrong})
        self.assertCountEqual([(i["text"], i["kind"], i["owner"], i["quote"]) for i in result["items"]],
                              [(task,"task","","system: "+task), (question,"question","","system: "+question)])

    def test_owner_requires_a_named_person_in_the_evidence(self):
        from workers.assistant.local import verified
        for name, expected in [("Ana","Ana"), ("mic",""), ("voice-a8920",""), ("Absent",""), ("An","")]:
            item = dict(kind="task",text="Review",quote="I will review the plan.",owner=name)
            source = "Ana" if name in ("Absent","An") else name
            self.assertEqual(list(verified([item], f"[00:20] {source}: "+item["quote"]))[0]["owner"], expected)
