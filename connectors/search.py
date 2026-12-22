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
    data["sources"] = hits + data.get("sources", [])
    return status
