#!/usr/bin/env python3
"""Mistakes planted in a part's Bravo, one at a time, to see whether its check finds them.

    tools/bravotest/plant.py FILE.bravo COUNT -- COMMAND...
    tools/bravotest/plant.py FILE.bravo --one OLD NEW -- COMMAND...

A copy of FILE's folder is made; in the copy, one small mistake is put into FILE at a place
picked by chance (a number one more, plus for minus, `<` for `<=`, `and` for `or`, a `not`
left out, `min` for `max`, ...), and COMMAND is run with BRAVO_PARTS naming the copy, which
`bravotest` reads the parts from. A mistake the checker turns down isn't counted. Each one
the check doesn't find is said, with its line, for a person to look at: it's either
something the check's files don't try, or no mistake at all (two ways of saying the same).
A mistake that makes the check run on without end counts as found (it's stopped after
PLANT_SECONDS seconds, 120 unless said). The same mistakes every time (the dice are seeded
by FILE's name and COUNT). PLANT_SHARD=K/N: the Kth (from 0) of N shares of them, so that
several runs plant them side by side (`tools/lists/plant`). PLANT_THEN=NAME=VALUE,...: what
a quick check doesn't find is tried once more with these set, a larger check that would take
too long for every mistake. PLANT_LINES=40-60,112: only in those of FILE's lines (new work
in an old file). PLANT_HALF=learn or rest: only in that half of the places there are, always
the same halves (what the questions asked on Theos are picked by, and what they're tried
with after). PLANT_SAID=FILE: what COMMAND said of each is added to FILE. `--one OLD NEW`: one mistake chosen by hand, OLD (which must be
in FILE just once) made NEW: for seeing that a new file catches what was missed."""
import os, random, re, resource, shutil, subprocess, sys, tempfile, zlib

file = sys.argv[1]
one = sys.argv[3:5] if sys.argv[2] == "--one" else None
count = 1 if one else int(sys.argv[2])
command = sys.argv[sys.argv.index("--") + 1:]
folder, name = os.path.split(os.path.abspath(file))
tool = os.path.join(os.path.dirname(os.path.abspath(__file__)), "target", os.uname().machine + "-unknown-linux-gnu", "release", "bravotest")
tool = os.environ.get("BRAVOTEST", tool)
rng = random.Random(name + str(count))
shard, shards = map(int, os.environ.get("PLANT_SHARD", "0/1").split("/"))
limit = int(os.environ.get("PLANT_SECONDS", "120"))
only = [list(map(int, s.split("-"))) for s in os.environ.get("PLANT_LINES", "").split(",") if s]
half = os.environ.get("PLANT_HALF")
then = dict(s.split("=", 1) for s in os.environ.get("PLANT_THEN", "").split(",") if s)


def held():
    # A mistake can make a loop that never ends and fills the memory: the check is given
    # 1.5 GB of addresses and PLANT_SECONDS (120) seconds, and counts as having found it.
    resource.setrlimit(resource.RLIMIT_AS, (3 << 29, 3 << 29))


def finds(copy, more):
    try:
        said = subprocess.run(command, capture_output=True, text=True, env=dict(os.environ, BRAVO_PARTS=copy, **more), timeout=limit, preexec_fn=held)
        if os.environ.get("PLANT_SAID"):
            with open(os.environ["PLANT_SAID"], "a") as out:
                out.write(said.stdout)
        return "FAIL" in said.stdout or said.returncode != 0
    except subprocess.TimeoutExpired:
        return True


swaps = [(" + ", " - "), (" - ", " + "), (" < ", " <= "), (" <= ", " < "), (" > ", " >= "), (" >= ", " > "), (" and ", " or "), (" or ", " and "), ("not ", ""), ("min(", "max("), ("max(", "min("), (" is not ", " is "), (" div ", " mod "), (" * ", " + "), ("true", "false"), ("false", "true")]
lines = open(file).read().split("\n")
places = []
declaring = False
for k, line in enumerate(lines):
    code = line.split("--")[0]
    # (What a record's fields start as is given again by almost everything that makes one.)
    declaring = code.startswith("record ") or declaring and not code.startswith("end")
    if declaring:
        continue
    if only and not any(o[0] <= k + 1 <= o[-1] for o in only):
        continue
    if not code.strip() or code.lstrip().startswith(("record ", "use ", "function ", "end", "let as_", "    return nothing")):
        continue
    for old, new in swaps:
        for m in re.finditer(re.escape(old), code):
            places.append((k, m.start(), old, new))
    for m in re.finditer(r"(?<![\w.\"])\d+(?![\w.\"])", code):
        # (-1 is "none" or "nowhere" wherever it stands, and so is -2.)
        if m.group() == "1" and re.search(r"(^|[^\w)\]] ?)-$", code[:m.start()]):
            continue
        places.append((k, m.start(), m.group(), str(int(m.group()) + 1)))
rng.shuffle(places)
if half:
    places = [p for p in places if zlib.crc32(f"{lines[p[0]].strip()} {p[1]} {p[3]}".encode()) % 2 == (half == "learn")]
if one:
    text = "\n".join(lines)
    if text.count(one[0]) != 1:
        sys.exit(f"plant: `{one[0]}` is in {name} {text.count(one[0])} times, not once")
    k = text[:text.index(one[0])].count("\n")
    places = [(k, lines[k].index(one[0].split("\n")[0]), one[0], one[1])]
elif shards > 1:
    places = places[shard::shards]
    count = count // shards + (shard < count % shards)
found = missed = turned_down = later = 0
# (The check has to pass as things are, or every mistake would seem to be found.)
said = subprocess.run(command, capture_output=True, text=True)
if "FAIL" in said.stdout or said.returncode != 0:
    sys.exit("plant: the check fails before anything is planted:\n" + "\n".join(l for l in said.stdout.split("\n") if l.startswith("FAIL"))[:600])
root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
with tempfile.TemporaryDirectory() as top:
    # (At the same place in it as in the repository: a folder of Theos's own programs may use
    # the kernel's parts too, and the checker knows it by where it is.)
    inside = os.path.relpath(folder, root)
    copy = os.path.join(top, inside if not inside.startswith("..") else "parts")
    os.makedirs(copy)
    for other in os.listdir(folder):
        if other.endswith(".bravo"):
            shutil.copy(os.path.join(folder, other), copy)
    for k, at, old, new in places:
        if found + missed >= count:
            break
        changed = lines[:]
        changed[k] = lines[k][:at] + new + lines[k][at + len(old):]
        open(os.path.join(copy, name), "w").write("\n".join(changed))
        if "nothing wrong" not in subprocess.run([tool, "check", os.path.join(copy, name)], capture_output=True, text=True).stdout:
            turned_down += 1
            continue
        caught = finds(copy, {})
        if not caught and then:
            caught = finds(copy, then)
            later += caught
        if caught:
            found += 1
        else:
            missed += 1
            print(f"not found: line {k + 1}, `{old.strip()}` made `{new.strip()}`: {lines[k].strip()[:110]}", flush=True)
print(f"{found} of {found + missed} mistakes found ({turned_down} more were turned down by the checker" + (f"; {later} found only by the larger check)" if then else ")"))
