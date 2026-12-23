"""A stand-in for Ableton Live with AbletonOSC, for testing song edits without Live: it keeps
tracks, scenes, clips, devices and the Arrangement in memory and counts the messages.

    python bench/fake-live.py path/to/lookout-studio.exe
    python bench/fake-live.py --serve 120      only answer, for this many seconds, then say what was heard

Live can stay open: this uses ports of its own. It makes a song, then asks for changes, and checks
that every section and the timeline followed. It runs in a throwaway profile.

The playhead moves (eight times as fast after the first seconds) and the meters answer. SILENT=chords
gives that part a first instrument that makes no sound, QUIET=bass one that is far too quiet: the
request "wait 20" lets it listen along, then prints what it did about it.
"""
import glob, json, os, socket, struct, subprocess, sys, tempfile, threading, time

# As AbletonOSC does, everything that has arrived is answered at once, every TICK seconds (0.1 in Live)
PORT = int(os.environ.setdefault("LOOKOUT_OSC_PORT", "11010"))  # not Live's own, so Live can be open
TICK = float(os.environ.get("TICK", "0.02"))

def dec(b):
    def s(i):
        e = b.index(0, i)
        return b[i:e].decode("utf-8", "replace"), (e + 4) & ~3
    addr, i = s(0)
    tags, i = s(i)
    out = []
    for t in tags[1:]:
        if t == "s":
            v, i = s(i)
        else:
            v = struct.unpack(">i" if t == "i" else ">f", b[i:i + 4])[0]
            i += 4
        out.append(v)
    return addr, out

def enc(addr, args):
    p = lambda s: (s.encode() + b"\0").ljust((len(s.encode()) + 4) & ~3, b"\0")
    b = p(addr) + p("," + "".join("s" if isinstance(a, str) else "f" if isinstance(a, float) else "i" for a in args))
    for a in args:
        b += p(a) if isinstance(a, str) else struct.pack(">f" if isinstance(a, float) else ">i", a)
    return b

class Live(threading.Thread):
    def __init__(self):
        super().__init__(daemon=True)
        self.s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.s.bind(("127.0.0.1", PORT))
        self.tracks, self.scenes, self.clips, self.arr = [], [""], {}, {}
        self.n = self.asked = 0
        self.fired, self.unknown, self.errors, self.tuned, self.own = [], set(), [], {}, {}
        self.tempo, self.playing = 120.0, 0
        self.t0, self.vol, self.first = time.time(), {}, {}
        # the playhead counts on from here at the tempo of the moment (SPEED=1: at Live's own pace)
        self.speed, self.pos, self.when = float(os.environ.get("SPEED", 8)), 0.0, time.time()
        self.sounding, self.log = {}, []

    def beat(self):
        now = time.time()
        fast = self.speed if now - self.t0 > 5 else 1.0
        if self.playing: self.pos += (now - self.when) * fast * self.tempo / 60
        self.when = now
        return self.pos if self.playing else 0.0

    def meter(self, i):
        part = self.tracks[i]["name"].replace("Lookout ", "")
        dev = self.tracks[i]["dev"][:1]
        if part == os.environ.get("SILENT") and self.first.setdefault(i, dev) == dev: return 0.0
        return 0.2 if part == os.environ.get("QUIET") else {"drums": 0.8, "bass": 0.68, "chords": 0.6, "lead": 0.62}.get(part, 0.6)

    def run(self):
        # FREEZE=200:6 stands still for 6 s at message 200, as Live does now and then
        freeze = [int(v) for v in os.environ.get("FREEZE", "0:0").split(":")]
        self.s.setblocking(False)
        self.count = {}
        while True:
            try:
                b, _ = self.s.recvfrom(65536)
            except BlockingIOError:
                time.sleep(TICK)
                continue
            except ConnectionResetError:  # Windows: the asker hung up before the answer
                continue
            addr, a = dec(b)
            self.n += 1
            self.count[addr] = self.count.get(addr, 0) + 1
            if self.n == freeze[0]: time.sleep(freeze[1])
            try:
                r = self.do(addr, a)
            except (IndexError, KeyError) as e:  # Live's own errors come back like this
                self.errors.append((addr, a[:3], repr(e)))
                addr, r = "/live/error", [repr(e)]
            if r is not None:
                self.asked += 1
                self.s.sendto(enc(addr, r), ("127.0.0.1", PORT + 1))

    def do(self, x, a):
        T, C = self.tracks, self.clips
        if x == "/live/application/get/version": return [12, 0]
        if x == "/live/song/get/num_scenes": return [len(self.scenes)]
        if x == "/live/song/get/num_tracks": return [len(T)]
        if x == "/live/song/get/track_names": return [t["name"] for t in T]
        if x == "/live/song/get/is_playing": return [self.playing]
        if x == "/live/song/get/tempo": return [self.tempo]
        if x == "/live/song/get/current_song_time": return [self.beat()]
        if x == "/live/song/set/current_song_time": self.t0, self.pos, self.when = time.time(), float(a[0]), time.time(); return
        if x == "/live/song/stop_playing": self.beat(); self.playing = 0; return
        if x == "/live/song/stop_all_clips": self.sounding.clear(); return
        if x == "/live/track/stop_all_clips": self.sounding.pop(a[0], None); return
        if x == "/live/track/get/output_meter_level": return [a[0], self.meter(a[0]) if self.playing else 0.0]
        if x == "/live/track/set/volume": self.vol[a[0]] = a[1]; return
        if x == "/live/track/get/volume": return [a[0], self.vol.get(a[0], 0.85)]
        if x == "/live/clip/fire":
            assert (a[0], a[1]) in C, f"no clip at {a}"
            if not self.playing: self.pos, self.when, self.playing = 0.0, time.time(), 1
            self.sounding[a[0]] = a[1]
            self.log.append((round(self.beat(), 1), T[a[0]]["name"].replace("Lookout ", ""), a[1], round(self.tempo, 1)))
            return
        if x == "/live/song/delete_track":
            T.pop(a[0])
            # the tracks after it move along
            moved = {(k[0] - (k[0] > a[0]), k[1]): v for k, v in C.items() if k[0] != a[0]}
            C.clear(); C.update(moved)
            return
        if x == "/live/song/set/tempo": self.beat(); self.tempo = a[0]; return
        if x == "/live/song/start_playing": self.playing, self.t0, self.when = 1, time.time(), time.time(); return
        if x == "/live/song/create_scene": self.scenes.append(""); return
        if x == "/live/song/create_midi_track": T.append({"name": "MIDI", "dev": []}); return
        if x == "/live/track/set/name": T[a[0]]["name"] = a[1]; return
        if x == "/live/scene/get/name": return [a[0], self.scenes[a[0]]]
        if x == "/live/scene/set/name": self.scenes[a[0]] = a[1]; return  # Live sends no reply to this
        if x == "/live/scene/get/is_empty": return [a[0], int(not any(k[1] == a[0] for k in C))]
        if x == "/live/scene/fire": self.fired.append(a[0]); return
        if x == "/live/clip_slot/get/has_clip": return [a[0], a[1], int((a[0], a[1]) in C)]
        if x == "/live/clip_slot/delete_clip": C.pop((a[0], a[1]), None); return
        if x == "/live/clip_slot/create_clip": C[(a[0], a[1])] = {"len": a[2], "notes": []}; return
        if x == "/live/clip/add/notes":
            v = a[2:]
            C[(a[0], a[1])]["notes"] += [tuple(v[i:i + 5]) for i in range(0, len(v), 5)]
            return
        if x == "/live/clip/get/notes":
            ns = C[(a[0], a[1])]["notes"]
            if len(a) > 2: ns = [n for n in ns if a[4] <= n[1] < a[4] + a[5]]
            return a[:2] + [v for n in ns for v in n]
        if x == "/live/track/get/devices/name": return [a[0]] + T[a[0]]["dev"]
        if x == "/live/track/delete_device": T[a[0]]["dev"].pop(a[1]); return  # nor to this
        if x == "/live/browser/load":
            D = T[a[0]]["dev"]
            if len(a) > 3 and a[3]: del D[:1]; D.insert(0, a[2])
            else: D.append(a[2])
            return [a[0], a[2]]
        if x == "/live/device/sidechain": T[a[0]]["dev"][a[1]] = a[-1]; return [a[0]]
        if x.startswith("/live/device/get/parameters/"):
            return a[:2] + {"name": ["Device On", "Filter Cutoff", "Reverb Decay", "Transpose"], "value": [1.0, 0.5, 0.5, 0.0], "min": [0.0] * 3 + [-48.0], "max": [1.0] * 3 + [48.0]}[x.split("/")[-1]]
        if x == "/live/clip/automate":
            if a[3] == 3: self.tuned[T[a[0]]["name"]] = self.tuned.get(T[a[0]]["name"], 0) + (len(a) - 4) // 2
            return [1]
        if x == "/live/simpler/slice":
            # Live's own loop if it's on this PC, cut in even parts, so the listening is real
            mine = os.path.join(os.environ.get("LOOKOUT_USER_LIBRARY", ""), "Samples", "Lookout", T[a[0]]["dev"][0] + ".wav")
            f = mine if os.path.isfile(mine) else next(iter(glob.glob("C:/ProgramData/Ableton/*/Resources/Core Library/Samples/Loops/*/*/" + glob.escape(T[a[0]]["dev"][0]) + ".[wa][ai][vf]")), "")
            n = int(os.environ.get("SLICES", 16))
            size = os.path.getsize(f) // 6 if f else 0
            return [a[0], n, 0, f.replace("\\", "/"), size, 44100] + [i * size // n for i in range(n)] if f else [a[0], n, 0, "", 0, 0]
        if x == "/live/simpler/own": self.own[T[a[0]]["name"]] = (T[a[0]]["dev"][a[1]], a[2], a[3], round(a[4], 1), len(a) - 5); return [a[0]] + ([0] + a[6:] if a[2] == 2 else [])
        if x == "/live/simpler/cuts": return [a[0]] + sorted({1, *a[2:]})
        if x == "/live/arrangement/clear": self.arr[a[0]] = []; return [a[0]]
        if x == "/live/arrangement/place":
            if (a[0], a[1]) not in C: return [a[0], a[2], 0.0]
            self.arr.setdefault(a[0], []).append((a[2], list(C[(a[0], a[1])]["notes"])))
            return [a[0], a[2], float(C[(a[0], a[1])]["len"])]
        if x in ("/live/clip/set/name", "/live/song/set/root_note", "/live/song/set/scale_name") or "/set/" in x or "stop" in x or "/show" in x: return
        self.unknown.add(x)

def main():
    exe = sys.argv[1]
    live = Live()
    live.start()
    if exe == "--serve":
        time.sleep(float(sys.argv[2]))
        print("tracks", [(t["name"], t["dev"][:1]) for t in live.tracks])
        print("launched:", *live.log, sep="\n  ")
        print("errors:", live.errors[:10], "unanswered:", sorted(live.unknown))
        return
    tmp = tempfile.mkdtemp()
    # a throwaway profile: the real session and memory stay as they are
    os.environ["USERPROFILE"] = tmp
    os.environ["LOOKOUT_MEMORY"] = os.path.join(tmp, "mem.jsonl")
    os.environ["LOOKOUT_USER_LIBRARY"] = os.path.join(tmp, "User Library")  # copies of samples go here
    p = subprocess.Popen([exe, "--mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
    ids = iter(range(1, 999))
    def call(method, params):
        i = next(ids)
        p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params}) + "\n")
        p.stdin.flush()
        while True:
            m = json.loads(p.stdout.readline())
            if m.get("id") == i:
                return m
    call("initialize", {})
    def ask(q):
        if q.startswith("wait "):
            show = lambda: {t["name"]: (t["dev"][0] if t["dev"] else None, round(live.vol.get(i, 0.85), 2)) for i, t in enumerate(live.tracks)}
            was = show()
            time.sleep(float(q.split()[1]))
            print(q, "-> changed:", {k: (was.get(k), v) for k, v in show().items() if was.get(k) != v})
            return
        live.n = live.asked = 0
        live.fired.clear()
        was = {k: list(v["notes"]) for k, v in live.clips.items()}
        t = time.time()
        r = call("tools/call", {"name": "studio_say", "arguments": {"request": q}})["result"]
        now = {k: v["notes"] for k, v in live.clips.items()}
        scenes = {k[1] for k in set(was) | set(now) if was.get(k) != now.get(k)}
        # the timeline holds exactly what the scenes hold, in order
        order = [i for i, n in enumerate(live.scenes) if n]
        same = all([c[1] for c in clips] == [now[(tr, s)] for s in order if (tr, s) in now] for tr, clips in live.arr.items() if live.tracks[tr]["name"].startswith("Lookout"))
        print(f"{q!r}: {time.time() - t:.1f} s here, {live.asked} questions of {live.n} messages; sections changed {len(scenes)} of {len(order)}; scenes fired {live.fired}; timeline matches scenes: {same}")
        print("    " + r["content"][0]["text"].replace("\n", "\n    ")[:int(os.environ.get("CHARS", "260"))])
    for q in sys.argv[2:] or ["make a pop song in A minor at 100 bpm", "make it darker", "make the song busier", "louder drums", "swap the chords for a pad", "add a bridge"]:
        ask(q)
    print("tracks", [(t["name"], t["dev"]) for t in live.tracks])
    print("unanswered addresses:", sorted(live.unknown))
    print("sample chops tuned:", live.tuned)
    print("own samples (device, mode, semitones, cents, slices):", *live.own.items(), sep="\n  ")
    print("errors:", live.errors[:10], len(live.errors))
    if os.environ.get("COUNT"): print("messages:", sorted(live.count.items(), key=lambda x: -x[1])[:20])
    p.kill()

if __name__ == "__main__":
    main()
