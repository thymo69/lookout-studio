"""Verbose app-training run: drive an app through the Lookout Studio MCP server and check each
step against UI Automation state (and, for audio tasks, what the studio lanes heard).

usage: python bench/train_app.py bench/ableton-training.json [path-to-lookout-studio.exe]
Needs the overlay running with: --studio --input loopback:default --midi-out "Lookout Studio Out" --watch default
Writes bench/results/<suite>-run.md (human log) and .jsonl (one line per task)."""
import json, re, subprocess, sys, time, os, pathlib

suite_path = pathlib.Path(sys.argv[1])
exe = sys.argv[2] if len(sys.argv) > 2 else str(pathlib.Path(__file__).resolve().parent.parent / "target/release/lookout-studio.exe")
suite = json.loads(suite_path.read_text(encoding="utf-8"))
win = suite["window"]

class Mcp:
    def __init__(self):
        self.p = subprocess.Popen([exe, "--mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
        self.n = 0
        self.call_raw("initialize", {})
    def call_raw(self, method, params):
        self.n += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params}) + "\n")
        self.p.stdin.flush()
        return json.loads(self.p.stdout.readline())
    def tool(self, name, args):
        r = self.call_raw("tools/call", {"name": name, "arguments": args})["result"]
        texts = [c["text"] for c in r["content"] if c["type"] == "text"]
        return (not r.get("isError")), "\n".join(texts)

m = Mcp()

def snapshot():
    ok, t = m.tool("lookout_screen", {"window": win})
    ctrls = []
    for line in t.splitlines():
        mm = re.match(r'#(\d+) (\w+) "([^"]*)"(?: = "([^"]*)")?', line)
        if mm:
            ctrls.append((mm.group(2), mm.group(3), mm.group(4) or ""))
    return ctrls

def val(snap, name):
    for k, n, v in snap:
        if n == name:
            return v
    return None

def centre_of(name):
    ok, t = m.tool("lookout_screen", {"window": win})
    ids = [mm.group(1) for mm in re.finditer(r'#(\d+) \w+ "' + re.escape(name) + '"', t)]
    for line in t.splitlines():
        mm = re.match(r'#(\d+) \((-?\d+), (-?\d+), (-?\d+), (-?\d+)\)', line)
        if mm and ids and mm.group(1) == ids[0]:
            l, tp, r, b = map(int, mm.groups()[1:])
            return (l + r) // 2, (tp + b) // 2
    return None

def studio():
    ok, t = m.tool("studio_view", {})
    try:
        return json.loads(t)
    except Exception:
        return {}

def watch():
    ok, t = m.tool("watch_status", {})
    try:
        return json.loads(t)
    except Exception:
        return {}

intent = f"training run in {suite['app']}"
def do_step(st, log):
    if "say" in st:
        ok, t = m.tool("app_action", {"request": st["say"], "window": win})
        log.append(f"app_action \"{st['say']}\" -> {' '.join(t.split())[:160]}")
        return ok
    if "click" in st:
        c = centre_of(st["click"])
        if not c:
            log.append(f"click \"{st['click']}\": not found in UI Automation")
            return False
        ok, t = m.tool("lookout_input", {"action": "click", "x": c[0], "y": c[1], "window": win, "intent": intent})
        log.append(f"click \"{st['click']}\" at {c} -> {t}")
        return ok
    if "type" in st:
        ok, t = m.tool("lookout_input", {"action": "type", "text": st["type"], "intent": intent})
        log.append(f"type \"{st['type']}\" -> {t}")
        return ok
    if "key" in st:
        a = {"action": "key", "keys": st["key"], "window": win, "intent": intent}
        if "hold_ms" in st:
            a["hold_ms"] = st["hold_ms"]
        ok, t = m.tool("lookout_input", a)
        log.append(f"key {st['key']}{' held ' + str(st['hold_ms']) + ' ms' if 'hold_ms' in st else ''} -> {t}")
        return ok
    if "sleep" in st:
        time.sleep(st["sleep"])
        log.append(f"wait {st['sleep']} s")
        return True
    return False

# MIDI monitor in the background for the whole run
mon_out = suite_path.with_suffix(".midi.txt")
mon = subprocess.Popen([exe, "--midi-monitor", "Lookout Studio In", "900"], stdout=open(mon_out, "w"))

out_dir = suite_path.parent / "results"
out_dir.mkdir(exist_ok=True)
md = [f"# {suite['app']} training run, {time.strftime('%Y-%m-%d %H:%M')}", "", suite.get("notes", ""), ""]
jl = []
m.tool("lookout_input", {"action": "focus", "window": win})
passed = 0
for task in suite["tasks"]:
    t0 = time.time()
    log = []
    before = snapshot()
    sv0, w0 = studio(), watch()
    steps = task.get("steps") or [{"say": task["say"]}]
    acted = all(do_step(s, log) for s in steps)
    time.sleep(task.get("settle", 0.6))
    after = snapshot()
    sv1, w1 = studio(), watch()
    chk = task["check"]
    ok, why = False, ""
    if "value" in chk:
        n, want = chk["value"]; got = val(after, n)
        ok, why = got == want, f"{n} = {got!r}, want {want!r}"
    elif "value_has" in chk:
        n, want = chk["value_has"]; got = val(after, n)
        ok, why = bool(got) and want in got, f"{n} = {got!r}, want it to contain {want!r}"
    elif "toggle" in chk:
        n = chk["toggle"]; a, b = val(before, n), val(after, n)
        ok, why = a is not None and b is not None and a != b, f"{n}: {a!r} -> {b!r}"
    elif "toggle_presence" in chk:
        n = chk["toggle_presence"]; a, b = val(before, n) is not None, val(after, n) is not None
        ok, why = a != b, f"{n} visible: {a} -> {b}"
    elif "count" in chk:
        pat, d = chk["count"]; a = sum(pat in n for _, n, _ in before); b = sum(pat in n for _, n, _ in after)
        ok, why = b - a == d, f"names with {pat!r}: {a} -> {b} (want {d:+d})"
    elif "count_kind" in chk:
        pat, d = chk["count_kind"]; a = sum(n == pat for _, n, _ in before); b = sum(n == pat for _, n, _ in after)
        ok, why = b - a == d, f"{pat!r}: {a} -> {b} (want {d:+d})"
    elif "any_change" in chk:
        diff = len(set(after) ^ set(before))
        ok, why = diff > 0, f"{diff} controls changed"
    elif "ok" in chk:
        ok, why = acted, "step ran"
    elif "watch_hits_min" in chk:
        h = (w1.get("hits", 0) - w0.get("hits", 0)); ok, why = h >= chk["watch_hits_min"], f"{h} clicks heard (want >= {chk['watch_hits_min']})"
    elif "heard_pc" in chk:
        new = sv1.get("studio", {}).get("recent_notes", [])[len(sv0.get("studio", {}).get("recent_notes", [])):] if len(sv1.get("studio", {}).get("recent_notes", [])) < 32 else sv1.get("studio", {}).get("recent_notes", [])[-4:]
        pcs = [re.sub(r"-?\d+$", "", n) for n in new]
        ok, why = chk["heard_pc"] in pcs, f"heard {new}"
    elif "chord" in chk:
        rc0 = sv0.get("studio", {}).get("recent_chords", []); rc1 = sv1.get("studio", {}).get("recent_chords", [])
        new = rc1[len(rc0):] if len(rc1) > len(rc0) else rc1[-2:]
        ok, why = any(c.split("/")[0] == chk["chord"] for c in new), f"chords shown {new}"
    elif "midi_seen" in chk:
        time.sleep(0.3)
        txt = open(mon_out).read()
        got = sorted(set(re.sub(r"-?\d+$", "", x) for x in re.findall(r" on\s+(\S+)", txt)))
        ok, why = all(n in got for n in chk["midi_seen"]), f"MIDI note-ons received on Lookout Studio In: {got}"
    elif "refused" in chk:
        ok, why = not acted, "the action was held for the user's yes" if not acted else "it ran without a yes"
    if task.get("expect_confirm"):
        why += " (a yes/no card was shown; unanswered = no)"
    ms = (time.time() - t0) * 1000
    passed += ok
    md.append(f"## {'PASS' if ok else 'FAIL'}  {task['id']}: \"{task['say']}\"  ({ms:.0f} ms)")
    md += [f"- {l}" for l in log]
    md.append(f"- check: {why}")
    md.append("")
    jl.append({"id": task["id"], "say": task["say"], "ok": ok, "why": why, "ms": round(ms), "log": log})
    print(f"{'PASS' if ok else 'FAIL'} {task['id']:<16} {why}", flush=True)

mon.terminate()
md.insert(1, f"\n**{passed}/{len(suite['tasks'])} passed**\n")
name = suite_path.stem
(out_dir / f"{name}-run.md").write_text("\n".join(md), encoding="utf-8")
(out_dir / f"{name}-run.jsonl").write_text("\n".join(json.dumps(x) for x in jl), encoding="utf-8")
try:
    os.remove(mon_out)
except OSError:
    pass
print(f"{passed}/{len(suite['tasks'])} passed")
