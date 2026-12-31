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
            if not visible([item]):
                continue
            source = next((at for at, line in batch if item["quote"] in line), None)
            key = item["kind"], item["quote"].casefold()
            if source is not None and key not in seen:
                seen.add(key)
                found.append(dict(item, at=source, phase=phase))

    def speaker(line):
        match = re.match(r"^\[\d+:\d+\]\s+([^:]+):", line)
        return match[1] if match else None

    def advance(at):
        nonlocal previous
        if speed > 0:
            time.sleep(max(0, at - previous) / speed)
        previous = at

    for at, line in turns(text):
        if batch:
            first = batch[0][0]
            deadline = min(first + 90, max(first + 30, batch[-1][0] + 10))
            if len(batch) > 1:
                before, last = (speaker(entry[1]) for entry in batch[-2:])
                if before and last and before != last:
                    deadline = min(deadline, max(first + 30, batch[-1][0]))
            if at >= deadline:
                advance(deadline)
                collect(batch, "live")
                batch.clear()
        advance(at)
        batch.append((at, line))
        if at - batch[0][0] >= 30 and len(batch) > 1:
            before, last = (speaker(entry[1]) for entry in batch[-2:])
            if before and last and before != last:
                collect(batch, "live")
                batch.clear()
    if batch:
        collect(batch, "live")
    final = list(turns(text))
    if final:
        collect(final, "final")
    return found


def visible(items):
    return [item for item in items if not any(item.get(flag) for flag in
            ("hidden", "superseded", "dismissed", "replaced"))]


def evaluate(found, labels, window=60):
    """Match each eligible prediction and reference at most once, independent of order."""
    from collections import deque
    found, labels = visible(found), visible(labels)
    # Function words alone cannot establish that two events mean the same thing.
    ignored = set(("a an and are as at be by can do for from have i in is it of on or that the to we will with "
                   "ao aos as com da das de do dos e em eu na nas no nos o os ou para por que um uma vamos vou é").split())
    def words(item):
        return set(re.findall(r"\w+", item["text"].casefold())) - ignored

    vocabulary = [words(label) for label in labels]
    neighbors = []
    for item in found:
        possible = []
        tokens = words(item)
        for index, target in enumerate(labels):
            gap = abs(item["at"] - target["at"])
            if item["kind"] != target["kind"] or gap > window:
                continue
            common = tokens.intersection(vocabulary[index])
            if common:
                possible.append((gap, -len(common), index))
        neighbors.append([index for _, _, index in sorted(possible)])

    # A flexible match can move to free a label for a more constrained item.
    owner, assignment = {}, {}
    for start in range(len(found)):
        queue = deque([start])
        via = {}
        while queue:
            candidate = queue.popleft()
            for label in neighbors[candidate]:
                if label in via:
                    continue
                via[label] = candidate
                if label in owner:
                    queue.append(owner[label])
                    continue
                while label is not None:
                    item = via[label]
                    owner[label] = item
                    previous = assignment.get(item)
                    assignment[item] = label
                    label = previous
                queue.clear()
                break
    total = len(owner)
    return dict(matches=total, precision=total/len(found) if found else None,
                recall=total/len(labels) if labels else None)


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
