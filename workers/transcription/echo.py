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
