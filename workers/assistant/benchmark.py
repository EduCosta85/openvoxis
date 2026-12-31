"""Replay labeled meetings without recording the source text or the answers in the report."""
import argparse
import json
from pathlib import Path

from workers.assistant.replay import evaluate, replay, visible


def benchmark(cases, model, run=replay, by_kind=False):
    totals = {}
    for case in cases:
        text, language, labels = case["transcript"], case["language"], visible(case["labels"])
        items = visible(run(text, model, language, 0))
        if any(not item["quote"] or item["quote"] not in text for item in items):
            raise ValueError("Found an unsupported quote")
        for phase, subset in (("live", [i for i in items if i["phase"] == "live"]), ("combined", items)):
            groups = [(phase, subset, labels)]
            if by_kind:
                for kind in sorted({item["kind"] for item in subset + labels}):
                    groups.append((f"{phase}/{kind}", [i for i in subset if i["kind"] == kind],
                                   [i for i in labels if i["kind"] == kind]))
            for bucket, predictions, targets in groups:
                matched = evaluate(predictions, targets, window=6)["matches"]
                for group in (language, "all"):
                    key = f"{group}/{bucket}"
                    row = totals.setdefault(key, dict(meetings=0, expected=0, returned=0, matched=0))
                    row["meetings"] += 1
                    row["expected"] += len(targets)
                    row["returned"] += len(predictions)
                    row["matched"] += matched
    for row in totals.values():
        row["precision"] = row["matched"] / row["returned"] if row["returned"] else None
        row["recall"] = row["matched"] / row["expected"] if row["expected"] else None
    return totals


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases", type=Path)
    parser.add_argument("--model", required=True)
    parser.add_argument("--by-kind", action="store_true", help="Show separate scores for each event kind")
    args = parser.parse_args()
    data = json.loads(args.cases.read_text(encoding="utf-8"))
    print(json.dumps(benchmark(data, args.model, by_kind=args.by_kind), indent=2))
