"""Read-only sources. No meeting-derived commands or file names."""
import http.client
import json
import os
import re
import subprocess
from pathlib import Path

SAFE_TYPES = {".md", ".txt", ".rst", ".py", ".rs", ".ts", ".tsx", ".js", ".java",
              ".go", ".cpp", ".swift", ".cs", ".dsl", ".kt"}
PRIVATE = re.compile(r"secret|credential|password|auth.?token|private.?key|\.env|\.netrc", re.I)


def safe_file(name):
    return (not any(part.startswith(".") for part in name.replace("\\", "/").split("/"))
            and not PRIVATE.search(name) and Path(name).suffix.lower() in SAFE_TYPES)


def git_search(root, question):
    """Read only regular blobs at stage zero, never links or working tree paths."""
    root = Path(root)
    if not (root / ".git").exists():
        raise ValueError("Select the root of a Git repository")
    terms = set(re.findall(r"\w{4,}", question.casefold()))
    if not terms:
        return []
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(GIT_NO_LAZY_FETCH="1", GIT_OPTIONAL_LOCKS="0", GIT_TERMINAL_PROMPT="0")
    command = ["git", "--no-pager", "-c", "core.fsmonitor=false", "-C", str(root)]
    def git(*args, data=None):
        return subprocess.run(command + list(args), env=env, input=data, capture_output=True,
                              timeout=10, check=True).stdout

    blobs = {}
    for entry in git("ls-files", "--stage", "-z").split(b"\0"):
        if not entry:
            continue
        info, filename = entry.split(b"\t", 1)
        mode, oid, stage = info.split()
        name = filename.decode("utf8", "replace")
        if mode in (b"100644", b"100755") and stage == b"0" and safe_file(name):
            blobs[oid] = name
        if len(blobs) >= 5000:
            break
    if not blobs:
        return []
    sizes = git("cat-file", "--batch-check", data=b"\n".join(blobs)+b"\n")
    selected, total = [], 0
    for line in sizes.splitlines():
        parts = line.split()
        if len(parts) != 3 or parts[1] != b"blob" or parts[0] not in blobs:
            continue
        size = int(parts[2])
        if size <= 256 * 1024 and total + size <= 16 * 1024 * 1024:
            selected.append(parts[0])
            total += size
    if not selected:
        return []
    raw = git("cat-file", "--batch", data=b"\n".join(selected)+b"\n")
    pos, hits = 0, []
    for oid in selected:
        end = raw.index(b"\n", pos)
        key, kind, length = raw[pos:end].split()
        if key != oid or kind != b"blob":
            raise ValueError("Git object changed")
        pos = end + int(length) + 2
        for n, line in enumerate(raw[end+1:pos-1].decode("utf8", "replace").splitlines(), 1):
            if PRIVATE.search(line):
                continue
            score = len(terms.intersection(re.findall(r"\w{4,}", line.casefold())))
            if score:
                hits.append((score, f"{root.name}/{blobs[key]}:{n}", line[:600]))
    return [(name, text) for _, name, text in sorted(hits, reverse=True)[:5]]


def mcp_search(port, question):
    """Bounded MCP Streamable HTTP client for a trusted local search server."""
    client = http.client.HTTPConnection("127.0.0.1", int(port), timeout=6)
    headers = {"Content-Type": "application/json", "Accept": "application/json, text/event-stream"}
    def send(method, params, ident=None):
        payload = {"jsonrpc": "2.0", "method": method, "params": params}
        if ident is not None:
            payload["id"] = ident
        client.request("POST", "/mcp", json.dumps(payload), headers)
        response = client.getresponse()
        if not 200 <= response.status < 300:
            raise ValueError(f"MCP HTTP {response.status}")
        if response.getheader("Mcp-Session-Id"):
            headers["Mcp-Session-Id"] = response.getheader("Mcp-Session-Id")
        body = response.read(512001)
        if len(body) > 512000:
            raise ValueError("MCP response too large")
        if ident is None:
            return
        messages = [body]
        if "text/event-stream" in response.getheader("Content-Type", ""):
            messages = [line[5:] for line in body.splitlines() if line.startswith(b"data:")]
        for message in messages:
            obj = json.loads(message)
            if obj.get("id") == ident and "result" in obj:
                return obj["result"]
        raise ValueError("MCP returned no matching result")
    try:
        info = send("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                    "clientInfo": {"name": "OpenVoxis", "version": "0.1.0"}}, 1)
        headers["MCP-Protocol-Version"] = info["protocolVersion"]
        send("notifications/initialized", {})
        tools = send("tools/list", {}, 2)["tools"]
        allowed = [tool for tool in tools if tool.get("name") in {"memory_query", "search"}
                   and tool.get("annotations", {}).get("readOnlyHint") is True
                   and "query" in tool.get("inputSchema", {}).get("properties", {})]
        if not allowed:
            raise ValueError("No approved read-only MCP search tool")
        name = allowed[0]["name"]
        reply = send("tools/call", {"name": name, "arguments": {"query": question[:500]}}, 3)
        if reply.get("isError"):
            raise ValueError("MCP search failed")
        return [(f"MCP · {name} #{i+1}", item["text"][:3000])
                for i, item in enumerate(reply.get("content", [])[:4])
                if item.get("type") == "text" and isinstance(item.get("text"), str)]
    finally:
        client.close()


def attach_sources(data):
    question = data.get("question", "").strip()
    status = {"failed": [], "counts": {}}
    if not question:
        return status
    hits = []
    for name, enabled, search in (
        ("Git", data.get("root"), lambda: git_search(data["root"], question)),
        ("MCP", data.get("mcp"), lambda: mcp_search(os.environ["OPENVOXIS_MCP_PORT"], question)),
    ):
        if enabled:
            try:
                found = search()
                status["counts"][name] = len(found)
                hits.extend(found)
            except Exception:
                status["failed"].append(name)
    categories = data.get("categories")
    if isinstance(categories,list) and categories:
        try:
            items, counts, errors = stdio_search(question,categories)
            hits.extend(items)
            status["counts"].update(counts)
            status["failed"].extend(errors)
        except Exception:
            status["failed"].append("MCP stdio")
    data["sources"] = hits + data.get("sources", [])
    return status


def stdio_search(question, categories):
    """Use one explicitly configured local process, with at most three read-only calls."""
    import queue
    import threading
    choices = {
        "cards": ("search_cards", "cards_search"),
        "documents": ("search_documents", "search_docs", "documents_search"),
        "events": ("search_events", "events_search"),
    }
    requested = [key for key in choices if key in categories]
    if not requested:
        raise ValueError("No valid source selected")
    argv = json.loads(os.environ["OPENVOXIS_MCP_STDIO"])
    if (not isinstance(argv, list) or not argv or not all(isinstance(s,str) for s in argv)
            or not Path(argv[0]).is_absolute() or not Path(argv[0]).is_file()
            or Path(argv[0]).suffix.lower() in {".bat",".cmd"}):
        raise ValueError("Expected an absolute MCP executable path")
    env = {k:v for k,v in os.environ.items() if k.upper() in
           {"HOME","PATH","TEMP","TMP","TMPDIR","SYSTEMROOT","USERPROFILE","LANG","LOCALAPPDATA","APPDATA"}}
    proc = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            stderr=subprocess.DEVNULL, env=env, cwd=str(Path.home()))
    messages = queue.Queue(maxsize=32)

    def receive():
        try:
            for _ in range(32):
                line = proc.stdout.readline(512001)
                if not line or len(line)>512000:
                    break
                messages.put_nowait(json.loads(line))
        except (ValueError, OSError, queue.Full):
            pass
        finally:
            if not messages.full():
                messages.put_nowait(None)

    def rpc(method, params, ident=None):
        req = {"jsonrpc":"2.0","method":method,"params":params}
        if ident is not None:
            req["id"] = ident
        proc.stdin.write((json.dumps(req)+"\n").encode())
        proc.stdin.flush()
        if ident is None:
            return
        while True:
            msg = messages.get(timeout=5)
            if not isinstance(msg,dict):
                raise ValueError("Unexpected MCP reply")
            if msg.get("id")==ident:
                if "result" not in msg:
                    raise ValueError("MCP request failed")
                return msg["result"]

    reader = threading.Thread(target=receive,daemon=True)
    reader.start()
    try:
        rpc("initialize", {"protocolVersion":"2025-06-18","capabilities":{},
            "clientInfo":{"name":"OpenVoxis","version":"0.1.0"}},1)
        rpc("notifications/initialized",{})
        tools = rpc("tools/list",{},2)["tools"]
        allowed = {t["name"] for t in tools if t.get("annotations",{}).get("readOnlyHint") is True
                   and "query" in t.get("inputSchema",{}).get("properties",{})
                   and set(t["inputSchema"].get("required",[])) <= {"query"}}
        hits = []
        failed = []
        counts = {}
        for ident,category in enumerate(requested,3):
            name = next((tool for tool in choices[category] if tool in allowed),None)
            label = "MCP · "+category
            if not name:
                failed.append(label)
                continue
            try:
                reply = rpc("tools/call",{"name":name,"arguments":{"query":question[:500]}},ident)
                if reply.get("isError"):
                    raise ValueError("Lookup failed")
                items = [item["text"][:3000] for item in reply.get("content",[])[:3]
                         if item.get("type")=="text" and isinstance(item.get("text"),str)]
                counts[label] = len(items)
                hits.extend((f"{label} #{index+1}",text) for index,text in enumerate(items))
            except (ValueError, OSError, queue.Empty):
                failed.append(label)
        return hits, counts, failed
    finally:
        proc.stdin.close()
        try:
            proc.wait(timeout=0.5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
        reader.join(timeout=1)
        proc.stdout.close()


def sections(query):
    """An explicitly configured read-only local section index."""
    port = int(os.environ["OPENVOXIS_SECTIONS_PORT"])
    if not 1 <= port <= 65535:
        raise ValueError("Invalid section index port")
    client = http.client.HTTPConnection("127.0.0.1", port, timeout=6)
    try:
        client.request("POST", "/v1/sections/search", json.dumps({"query": query[:500], "limit": 8}),
                       {"Content-Type":"application/json", "Accept":"application/json"})
        response = client.getresponse()
        if response.status != 200:
            raise ValueError("Section search failed")
        raw = response.read(512001)
        if len(raw) > 512000:
            raise ValueError("Sections too large")
        rows = json.loads(raw)["sections"]
        if not isinstance(rows, list):
            raise ValueError("Expected sections")
        return [(item["title"].strip()[:200], item["text"].strip()[:2400]) for item in rows
                if isinstance(item, dict) and all(isinstance(item.get(k), str) and item[k].strip()
                                                for k in ("title", "text"))][:8]
    finally:
        client.close()


def lookup_context(request):
    """One explicit topic lookup. Ignore transcript, agenda and renderer-provided results."""
    query = request.get("question", "").strip()[:500]
    if not query:
        raise ValueError("Enter a lookup topic")
    source = request.get("lookup")
    if source == "sections":
        try:
            hits = sections(query)
            return {"sources":hits, "counts":{"Sections":len(hits)}, "failed":[]}
        except (KeyError, ValueError, OSError, TypeError, http.client.HTTPException):
            return {"sources":[], "counts":{}, "failed":["Sections"]}
    if source not in ("git", "mcp", "cards", "documents", "events"):
        raise ValueError("Unknown context source")
    data = {"question": query, "mcp": source == "mcp"}
    if source == "git":
        if not request.get("root"):
            raise ValueError("Select a repository")
        data["root"] = request["root"]
    elif source != "mcp":
        data["categories"] = [source]
    status = attach_sources(data)
    return {"sources": [(name[:200], body[:2400]) for name, body in data["sources"][:8]], **status}


def lookup_topics(request, progress=None):
    """Run only distinct, explicitly selected topics in a single cancellable job."""
    if "topics" not in request:
        if progress:
            progress("lookup", 1, 1)
        return lookup_context(request)
    raw = request["topics"]
    if not isinstance(raw, list) or not 1 <= len(raw) <= 8 or any(
            not isinstance(q, str) or not q.strip() or len(q) > 500 for q in raw):
        raise ValueError("Choose one to eight topics of up to 500 characters")
    result = {"sources": [], "failed": [], "counts": {}}
    seen = set()
    topics = list(dict.fromkeys(q.strip() for q in raw))
    for index, topic in enumerate(topics, 1):
        if progress:
            progress("lookup", index, len(topics))
        single = lookup_context({"lookup": request["lookup"], "root": request.get("root"), "question": topic})
        result["failed"].extend(f"{name} · {topic[:80]}" for name in single["failed"])
        result["counts"][topic] = len(single["sources"])
        for name, body in single["sources"]:
            if body not in seen:
                seen.add(body)
                result["sources"].append((f"{name[:200]} · {topic[:80]}", body[:2400]))
    return result
