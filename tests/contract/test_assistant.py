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

    def test_windows_keep_utterances_and_do_not_drop_text(self):
        from workers.assistant.local import windows
        text="a"*11995+"\n[01:00] ship the plan\n"+"x"*18000
        chunks=list(windows(text))
        self.assertEqual("".join(chunks),text)
        self.assertTrue(chunks[1].startswith("[01:00] ship"))
        self.assertLessEqual(max(map(len,chunks)),12000)

    def test_context_budget_prioritizes_specific_sources(self):
        from workers.assistant.local import relevant_sources
        entries=[(str(i),"release schedule "+str(i)) for i in range(12)]
        entries += [("specific","Product release schedule\nFriday"),("duplicate","Product release schedule\nFriday")]
        hits=relevant_sources("product release schedule",entries)
        self.assertEqual(len(hits),8)
        self.assertEqual(hits[0],entries[-2])
        self.assertEqual(sum("Friday" in text for _,text in hits),1)


class MeetingFields(unittest.TestCase):
    def test_distinct_citations_and_history_is_not_evidence(self):
        data = dict(model="fake", language="English", question="What changed?",
                    transcript="Brief call", agenda="Release", notes="March 9",
                    glossary="Atlas", screens=[[42, "Build 17", "Blue graph"]],
                    items=[{"text": "Run tests"}, {"text": "Gone", "hidden": True}],
                    recent=[{"question": "When?", "answer": "Yesterday"}],
                    sources=[["other", "changed something"]])
        for text, origin in [("March 9", "Notes"), ("Release", "Agenda"), ("Atlas", "Glossary"),
                             ("Run tests", "Assistant item"), ("Build 17", "Screen OCR · 42s"),
                             ("Blue graph", "Figure description · 42s"), ("Yesterday", None), ("Gone", None)]:
            def generate(model, prompt):
                self.assertIn("Yesterday", prompt)
                self.assertNotIn("Gone", prompt)
                return {"answer": text, "quote": text}
            replies = respond(data, generate)["answers"]
            self.assertEqual([r["source"] for r in replies], [origin] if origin else [])

    def test_notes_cannot_become_speech(self):
        data = dict(model="fake", language="English", transcript="Hello", notes="Secret task")
        result = respond(data, lambda *_: {"items":[{"kind":"task","text":"Go","quote":"Secret task"}]})
        self.assertEqual(result["items"], [])

class ContextCards(unittest.TestCase):
    def test_card_is_citable_in_chat_but_is_not_a_spoken_decision(self):
        data = dict(model="fixture", language="English", transcript="Good morning",
                    cards=[dict(title="Plan",body="Release in March",collectionOnly=False),
                           dict(title="Section",body="Closed terminology",collectionOnly=True),
                           dict(title="Retired",body="Withdrawn",dismissed=True,collectionOnly=False)])
        def collect(model, prompt):
            self.assertIn("Closed terminology", prompt)
            self.assertNotIn("Withdrawn", prompt)
            return dict(items=[dict(kind="decision",text="March",quote="Release in March")])
        self.assertFalse(respond(data,collect)["items"])
        def chat(model, prompt):
            self.assertNotIn("Closed terminology", prompt)
            self.assertNotIn("Withdrawn", prompt)
            return dict(answer="March",quote="Release in March")
        answer=respond(dict(data,question="When is the release?"),chat)["answers"][0]
        self.assertEqual(answer["source"],"Card · Plan")

    def test_card_ranking_is_bounded_and_private_by_default(self):
        from workers.assistant.local import card_context
        cards=[dict(title="Notes",body=str(i),collectionOnly=False) for i in range(6)]
        cards += [dict(title="Priority",body="budget",collectionOnly=False),
                  dict(title="Private",body="budget budget")]
        ranked=card_context({"cards":cards},"budget",True)
        self.assertEqual(len(ranked),3)
        self.assertEqual(ranked[0],("Card · Priority","budget"))
        self.assertNotIn("Card · Private",dict(ranked))

class BeforeSpeech(unittest.TestCase):
    def test_chat_before_first_utterance_keeps_source_and_requires_evidence(self):
        data = dict(model="test",language="English",transcript="",question="Where?",agenda="Paris")
        answer = lambda *_: dict(answer="Paris",quote="Paris")
        result = respond(data,answer)
        self.assertEqual(result["answers"],[dict(answer="Paris",quote="Paris",source="Agenda")])
        self.assertEqual(result["items"],[])
        unsupported = dict(data,agenda="",recent=[{"question":"Where?", "answer":"Paris"}],
                           cards=[dict(title="Private",body="Paris",collectionOnly=True)])
        self.assertEqual(respond(unsupported,lambda *_: self.fail("No usable evidence"))["answers"],[])
        self.assertEqual(respond(dict(data,agenda="London"),answer)["answers"],[])
        with self.assertRaises(ValueError):
            respond(dict(data,question=""),answer)
