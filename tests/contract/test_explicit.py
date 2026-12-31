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

class BilingualTurns(unittest.TestCase):
    def collect(self, text):
        result = respond(dict(model="fixture", language="Portuguese", transcript=text), lambda *_: {})
        for item in result["items"]:
            self.assertIn(item["quote"], text)
            self.assertFalse(item["owner"])
        return [item["kind"] for item in result["items"]]

    def test_multiple_sentences_one_speaker(self):
        self.assertEqual(self.collect("[00:04] Jo: The tests are blocked. I can handle the migration. Who can help?"),
                         ["topic", "task", "question"])
        self.assertEqual(self.collect("[00:05] Lu: Os pedidos estão atrasados. Vamos adiar, ficou decidido. Posso cuidar da logística."),
                         ["topic", "decision", "task"])

    def test_offers_and_decisions_need_explicit_evidence(self):
        for line in ("I can't handle the rollout.", "I can take care of it unless plans change.",
                     "Posso assumir se sobrar tempo.", "Não posso cuidar da revisão.",
                     "Talvez vamos mudar, está decidido.", "We should wait, it isn't decided.",
                     "O prazo não está atrasado.", "The team is not discussing funding."):
            with self.subTest(line=line):
                self.assertEqual(self.collect("[00:02] Jo: "+line), [])
        self.assertEqual(self.collect("[00:06] Kim: I can handle the release?"), ["question"])

    def test_topic_and_duplicate_evidence(self):
        self.assertEqual(self.collect("[00:00] Jo: The team is discussing logistics."), ["topic"])
        text = "[00:00] Jo: O time está discutindo manutenção. Vou preparar o relatório."
        self.assertEqual(self.collect(text), ["topic", "task"])
        item = dict(kind="task", text="Preparar relatório", quote="Vou preparar o relatório.")
        result = respond(dict(model="fixture", language="Portuguese", transcript=text),
                         lambda *_: dict(items=[item]))
        self.assertCountEqual([x["kind"] for x in result["items"]], ["topic","task"])

    def test_wrong_predictions_in_compound_turn_and_tentative_offer(self):
        from workers.assistant.local import verified
        transcript = ("[00:00] Jo: We decided to stop. Who can help?\n"
                      "[00:10] Lu: Talvez eu possa verificar depois.\n"
                      "[00:20] Kim: I will call if the budget changes.\n"
                      "[00:30] Lu: Não vou assumir a entrega.")
        predictions = [dict(kind=kind, quote=quote, text="Bad prediction") for kind, quote in [
            ("decision","Who can help?"), ("clarification","Talvez eu possa verificar depois."),
            ("task","I will call"), ("task","assumir a entrega")]]
        self.assertEqual(list(verified(predictions, transcript)),
                         [dict(kind="question",text="Who can help?",quote="Who can help?",owner="")])

    def test_mixed_turn_replay_without_predictions(self):
        import json
        from pathlib import Path
        from workers.assistant.benchmark import benchmark
        from workers.assistant.replay import replay
        cases = json.loads((Path(__file__).parents[1]/"fixtures"/"mixed-turns.json").read_text(encoding="utf8"))
        def run(*args):
            return replay(*args, generate=lambda data: respond(data, lambda *_: {}))
        for metric in benchmark(cases, "fixture", run).values():
            self.assertEqual(metric["expected"], metric["matched"])
            self.assertEqual(metric["returned"], metric["matched"])

    def test_explicit_clarifications_and_indirect_agreements(self):
        for text,kind in [
            ("Para esclarecer, o código é interno.","clarification"),
            ("In other words, only reviewers may edit.","clarification"),
            ("Ficou combinado que o envio será na terça.","decision"),
            ("Noon is the time we agreed on.","decision"),
            ("We settled on a shorter pilot.","decision"),
            ("Deixe comigo que eu reviso as notas.","task"),
            ("Ficou combinado que o prazo muda?","question"),
        ]:
            self.assertEqual(self.collect("[00:00] Jo: "+text),[kind])
        for text in ("Acho que ficou combinado que eu ligo.", "Deixa comigo que eu não vou.",
                     "Perhaps we settled on that.", "That is not the date we agreed on."):
            self.assertEqual(self.collect("[00:00] Jo: "+text),[])

    def test_owner_must_not_come_from_a_different_sentence(self):
        from workers.assistant.local import verified
        item=dict(kind="task",owner="Kim",text="Prepare report",quote="I will prepare the report.")
        transcript="[00:02] Jo: Kim is absent. I will prepare the report."
        self.assertEqual(list(verified([item],transcript))[0]["owner"],"")

    def test_distinguish_decisions_from_negations_and_recurring_work(self):
        for sentence, kind in [
            ("Our final choice was the early train.", "decision"),
            ("We selected the blue prototype.", "decision"),
            ("A decisão final foi cancelar a visita.", "decision"),
            ("Isso significa que teremos mais tempo.", "clarification"),
            ("Eu entrego a planilha amanhã.", "task"),
            ("Eu entrego a planilha todo mês.", "topic"),
            ("We picked up the parcel.", "topic"),
            ("We picked nothing.", "topic"),
            ("Eu envio a lista hoje se houver tempo.", "topic"),
        ]:
            self.assertEqual(explicit_kind(sentence), kind, sentence)

    def test_social_expressions_and_non_agreements_are_not_events(self):
        from workers.assistant.local import verified
        for text in ("Muito obrigada pela presença.", "Thank you for joining.",
                     "We never agreed to cover the expense."):
            prediction = dict(kind="clarification", quote=text, text=text)
            self.assertEqual(list(verified([prediction], "[00:00] Chris: "+text)), [])

    def test_whole_turn_quote_does_not_swallow_neighboring_events(self):
        for first, expected in [("I will update our plan.", "task"), ("Our topic is travel.", "topic")]:
            for prefix in ("", "Jo: "):
                turn = first+" Who can attend?"
                data = dict(model="fixture", language="English", transcript="[00:09] Jo: "+turn)
                prediction = dict(kind="question",quote=prefix+turn,text="Who can attend?")
                result = respond(data, lambda *_: dict(items=[prediction]))
                self.assertCountEqual([(item["kind"],item["quote"]) for item in result["items"]],
                                      [(expected,first),("question","Who can attend?")])

    def test_ambiguous_full_turn_recovers_each_question_once(self):
        turn = "What is the plan? When do we meet?"
        data = dict(model="fixture", language="English", transcript="[00:09] Jo: "+turn)
        prediction = dict(kind="question",quote=turn,text="Plan?")
        result = respond(data, lambda *_: dict(items=[prediction]))
        self.assertCountEqual([item["quote"] for item in result["items"]],["What is the plan?","When do we meet?"])
