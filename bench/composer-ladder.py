"""The composer ladder: requests from one word to an exhibition brief, sent through
`lookout-studio --mcp` (studio_say) into a running Ableton Live; after each one, Live is read
back (tempo, Lookout tracks and instruments, scenes, Arrangement clips).

    python bench/composer-ladder.py [all|L3|L8...] [tag]

Writes ladder-<tag>.json to bench/ladder-out (or LADDER_OUT). It writes songs into the open Live
set and replaces Lookout's saved session (producer.json): use a scratch set, and back that up.
"""
import json, subprocess, sys, time, os

HERE = os.path.dirname(os.path.abspath(__file__))
EXE = os.environ.get("LOOKOUT_EXE") or os.path.join(HERE, "..", "target", "release", "lookout-studio.exe")
# results and a scratch memory file go here, so the run doesn't teach the real memory anything
SP = os.environ.get("LADDER_OUT") or os.path.join(HERE, "ladder-out")
os.makedirs(SP, exist_ok=True)
os.environ["LOOKOUT_MEMORY"] = os.path.join(SP, "mem.jsonl")

LADDER = [
    ("L1 one word", "beat"),
    ("L2 one word", "song"),
    ("L3 bare", "make a song"),
    ("L4 style", "make a house song"),
    ("L5 specifics", "make a dark techno song in F minor at 128 bpm"),
    ("L6 sentence", "write a dreamy pop song in E major at 100 bpm with a catchy lead melody and a long intro"),
    ("L7 detailed", "Write a melancholic jazzy lofi song in Bb minor at 76 bpm, about 3 minutes, with rhodes, upright bass and brushed drums. "
                    "Structure: intro, verse, chorus, verse, chorus, bridge, chorus, outro. Use a ii-V-i progression, add vinyl crackle, "
                    "and end on a soft piano outro."),
    ("L8 grand", "Compose a grand exhibition piece for a gallery opening that should leave the audience delighted: a cinematic, uplifting "
                 "synthwave anthem in D major at 108 bpm, about four minutes long. Open with a slow atmospheric intro of warm pads only, "
                 "then a verse with a pulsing bass and soft drums, a pre-chorus that builds tension, a soaring chorus with a big lead melody, "
                 "a quiet breakdown with just piano and strings, a key change up for the final chorus, and an outro that fades out. "
                 "Instruments: lush strings, a grand piano, a funky slap bassline and big gated drums. The mood is hopeful and nostalgic, "
                 "ending triumphant."),
]

class Mcp:
    def __init__(self):
        self.p = subprocess.Popen([EXE, "--mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
        self.id = 0
        self.call_raw("initialize", {})

    def call_raw(self, method, params):
        self.id += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params}) + "\n")
        self.p.stdin.flush()
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise RuntimeError("mcp closed")
            m = json.loads(line)
            if m.get("id") == self.id:
                return m

    def tool(self, name, args):
        r = self.call_raw("tools/call", {"name": name, "arguments": args}).get("result", {})
        return ("ERR " if r.get("isError") else "") + "\n".join(c.get("text", "") for c in r.get("content", []))

def osc(m, addr, args=None):
    t = m.tool("daw_call", {"address": addr, "args": args or [], "reply": True})
    try:
        return json.loads(t)
    except Exception:
        return t

def probe(m):
    st = json.loads(m.tool("daw_status", {}))
    out = {"tempo": st.get("tempo"), "tracks": [(t["name"], t["devices"]) for t in st["tracks"]]}
    n = osc(m, "/live/song/get/num_scenes")
    n = n[0] if isinstance(n, list) and n else 0
    names = []
    for i in range(n):
        r = osc(m, "/live/scene/get/name", [i])
        names.append(r[1] if isinstance(r, list) and len(r) > 1 else "")
    out["scenes"] = names
    arr = {}
    for i, (name, _) in enumerate(out["tracks"]):
        if name.startswith("Lookout"):
            r = osc(m, "/live/arrangement/clips", [i])
            if isinstance(r, list):
                arr[name] = len(r[1:]) // 3
    out["arrangement_clips"] = arr
    return out

def main():
    only = sys.argv[1] if len(sys.argv) > 1 else "all"
    tag = sys.argv[2] if len(sys.argv) > 2 else "before"
    results = []
    m = Mcp()
    for label, req in LADDER:
        if only != "all" and not label.startswith(only):
            continue
        t0 = time.time()
        reply = m.tool("studio_say", {"request": req})
        dt = time.time() - t0
        m.tool("daw_call", {"address": "/live/song/stop_playing", "args": []})
        pr = probe(m)
        results.append({"label": label, "request": req, "secs": round(dt, 1), "reply": reply, "live": pr})
        print(f"=== {label} ({dt:.1f}s)\n{reply}\n--- live: {json.dumps(pr)}\n", flush=True)
    m.p.stdin.close()
    json.dump(results, open(os.path.join(SP, f"ladder-{tag}.json"), "w"), indent=1)

main()
