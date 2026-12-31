"""Conservative cross-channel echo filtering for live and final turns."""
import os


def unique_turns(turns):
    if os.getenv("OPENVOXIS_ECHO") == "off":
        yield from sorted(turns)
        return
    # Remove only long, simultaneous, word-for-word copies on the microphone.
    import re
    from collections import defaultdict
    system = defaultdict(list)
    def words(text):
        return tuple(re.findall(r"\w+", text.casefold()))
    for at, source, _, text in turns:
        if source == "system":
            system[words(text)].append(at)
    for at, source, name, text in sorted(turns):
        key = words(text)
        if source == "mic" and len(key) >= 5 and any(abs(t-at) <= 0.75 for t in system[key]):
            continue
        yield at, source, name, text


def split_pauses(segments, silence_ms):
    """Restore gaps when VAD joins distant speech in a single decoder segment."""
    from math import isfinite
    from types import SimpleNamespace

    threshold = max(0.5, silence_ms / 1000)
    for segment in segments:
        words = getattr(segment, "words", None)
        if not words or len(words) < 2:
            yield segment
            continue
        # Never replace a transcript with incomplete alignment data.
        if ("".join(w.word for w in words).strip() != segment.text.strip()
                or any(w.start is None or w.end is None or not isfinite(w.start)
                       or not isfinite(w.end) or not 0 <= w.start <= w.end for w in words)
                or any(b.start < a.start for a, b in zip(words, words[1:]))):
            yield segment
            continue
        cuts = [i for i in range(1, len(words))
                if words[i].start - words[i-1].end >= threshold]
        if not cuts:
            yield segment
            continue
        first = 0
        for stop in cuts + [len(words)]:
            text = "".join(w.word for w in words[first:stop]).strip()
            if text:
                yield SimpleNamespace(start=words[first].start, end=words[stop-1].end, text=text)
            first = stop
