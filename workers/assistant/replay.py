"""Replay a synthetic or consented transcript into an explicitly selected local model."""
import argparse
import json
import re
import time
from pathlib import Path

from workers.assistant.local import respond


def turns(text):
    for line in text.splitlines():
        match = re.match(r"^\[(\d+):(\d+)\]\s*(.+)", line)
        if match:
            yield int(match[1]) * 60 + int(match[2]), line


def replay(text, model, language, speed, generate=respond):
    previous = 0
    batch = []
    found = []
    seen = set()

    def collect(batch, phase):
        for item in generate(dict(transcript="\n".join(line for _, line in batch),
                                  model=model, language=language))["items"]:
            if item.get("hidden") or item.get("superseded"):
                continue
            source = next((at for at, line in batch if item["quote"] in line), None)
            key = item["kind"], item["quote"].casefold()
            if source is not None and key not in seen:
                seen.add(key)
                found.append(dict(item, at=source, phase=phase))

    for at, line in turns(text):
        if speed > 0:
            time.sleep(max(0, at - previous) / speed)
        previous = at
        if batch and at - batch[0][0] >= 60:
            collect(batch, "live")
            batch.clear()
        batch.append((at, line))
    if batch:
        collect(batch, "live")
    final = list(turns(text))
    if final:
        collect(final, "final")
    return found


def evaluate(found, labels, window=60):
    found = [x for x in found if not x.get("hidden") and not x.get("superseded")]
    labels = [x for x in labels if not x.get("hidden") and not x.get("superseded")]
    matches = []
    used = set()
    for item in found:
        possible = []
        for index, target in enumerate(labels):
            gap = abs(item["at"] - target["at"])
            if index in used or item["kind"] != target["kind"] or gap > window:
                continue
            common = set(re.findall(r"\w+", item["text"].casefold())).intersection(
                re.findall(r"\w+", target["text"].casefold()))
            if common:
                possible.append((gap, -len(common), index))
        if possible:
            index = min(possible)[2]
            used.add(index)
            matches.append(index)
    return dict(matches=len(matches), precision=len(matches)/len(found) if found else None,
                recall=len(matches)/len(labels) if labels else None)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("transcript", type=Path)
    parser.add_argument("--model", required=True)
    parser.add_argument("--language", default="English")
    parser.add_argument("--speed", type=float, default=0)
    parser.add_argument("--labels", type=Path)
    args = parser.parse_args()
    items = replay(args.transcript.read_text(encoding="utf-8"), args.model, args.language, args.speed)
    output = {"items": items}
    if args.labels:
        labels = json.loads(args.labels.read_text(encoding="utf-8"))["items"]
        output["evaluation"] = evaluate(items, labels)
        output["live"] = evaluate([x for x in items if x["phase"] == "live"], labels)
        output["by_kind"] = {kind: evaluate([x for x in items if x["kind"] == kind],
                                             [x for x in labels if x["kind"] == kind])
                             for kind in sorted({x["kind"] for x in items + labels})}
    print(json.dumps(output, ensure_ascii=False, indent=2))
