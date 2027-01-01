#!/usr/bin/env python3
"""A list of jobs, shared out over the computers there are (docs/sharing-work.md).

    tools/share.py LIST [ARGUMENTS...]   do a list: a file, `-` (read from the input), or the
                                         name of one in tools/lists or ~/.config/theos-share
    tools/share.py --plan LIST ...       only say what would be done where, and how long
    tools/share.py --computers           who there is to share with, and how each is
    tools/share.py --low LIST ...        give way: take a core only when nobody else waits
    tools/share.py --only NAME LIST ...  only that computer
    tools/share.py --out FOLDER ...      where each job's output goes (target/share/LIST)

The jobs run in a copy of the tree made when it starts, so the tree itself can be changed
meanwhile. Each goes to the computer that would be done with it first, by what it took the
last time; the longest go first; one whose computer goes away is done on another. Several
of these can run at once: a core is never given to two jobs.

A list is a job a line (an executable list is run, and what it says is the list):

    before :: COMMAND                    done here, in the tree, before the copy is made
    built :: PATH...                     what's built that the copy should have too
    NAME [what it needs] :: COMMAND      done in the copy, on whichever computer

What it needs, each if other than usual: `cores=N` (1), `mem=MB` (300, until it's been run
once), `on=NAME` (a computer, or what one is good for: a word of its `for`),
`after=NAME,NAME` (jobs that have to have passed), `holds=COMPUTER:CORES` (cores of another
that the command itself puts to work), `minutes=N` (a guess for its first time).

A command is told TREE (the copy), SHARED (the folder all of them see), COMPUTER and CORES.
"""
import fcntl, json, os, re, shlex, signal, subprocess, sys, tempfile, threading, time

HOME = os.path.expanduser("~")
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CONFIG = os.path.join(HOME, ".config/theos-share")
CACHE = os.path.join(HOME, ".cache/theos-share")
# What the copy leaves out: what's built or made by tests. (`built ::` in a list brings some.)
LEFT_OUT = [".git", "target", "/dist", "/esp", "/test-out"]


def one():
    """The far end: a job read from the input, done, and what came of it said. The input
    ending before that means whoever asked is gone, and the job is stopped."""
    job = json.loads(sys.stdin.readline())
    env = dict(os.environ, **job["env"])
    for folder in (HOME + "/.cargo/bin", HOME + "/.local/bin"):
        if folder not in env["PATH"].split(":") and os.path.isdir(folder):
            env["PATH"] = folder + ":" + env["PATH"]
    began = time.time()
    with open(job["out"], "w") as out:
        p = subprocess.Popen(["bash", "-c", job["command"]], cwd=job["env"]["TREE"], env=env, stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT, start_new_session=True)

    def watch():
        if not sys.stdin.read(1):
            try:
                os.killpg(p.pid, signal.SIGKILL)
            except OSError:
                pass

    threading.Thread(target=watch, daemon=True).start()
    _, status, used = os.wait4(p.pid, 0)
    code = os.waitstatus_to_exitcode(status)
    print(json.dumps({"code": code, "seconds": time.time() - began, "mb": used.ru_maxrss // 1024}), flush=True)
    os._exit(0)


class Computer:
    def __init__(self, name, said):
        self.name, self.ssh = name, said.get("ssh")
        self.shared = said.get("shared", CACHE)
        self.cores, self.memory = int(said.get("cores", os.cpu_count())), int(said.get("memory", 1 << 20))
        self.good_for, self.speed = said.get("for", "").split(), float(said.get("speed", 1))
        self.away = None

    def there(self):
        if not self.ssh:
            return True
        look = f"test -d {shlex.quote(self.shared)}/theos-share && cat /proc/loadavg"
        return subprocess.run(["ssh", "-n", "-o", "BatchMode=yes", "-o", "ConnectTimeout=8", self.ssh, look], capture_output=True).returncode == 0

    def start(self, job):
        here = os.path.join(self.shared, "theos-share", "share.py")
        command = ["python3", here, "--one"]
        if self.ssh:
            command = ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=8", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=4", self.ssh, shlex.join(command)]
        # (A session of its own: whatever kills this one's whole group leaves it to stop its job.)
        p = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, start_new_session=True)
        try:
            p.stdin.write(json.dumps(job) + "\n")
            p.stdin.flush()
        except OSError:
            pass
        return p


def computers():
    """~/.config/theos-share/computers: `[NAME]`, then `key = value` lines. None: this one."""
    found, at = {}, None
    try:
        for line in open(os.path.join(CONFIG, "computers")):
            line = line.split("#")[0].strip()
            if line.startswith("["):
                at = found.setdefault(line.strip("[]"), {})
            elif "=" in line:
                k, v = line.split("=", 1)
                at[k.strip()] = v.strip()
    except OSError:
        pass
    return [Computer(n, s) for n, s in found.items()] or [Computer(os.uname().nodename, {})]


class Job:
    def __init__(self, line):
        says, self.command = (s.strip() for s in line.split("::", 1))
        self.name, *needs = says.split()
        needs = dict(n.split("=", 1) for n in needs)
        self.cores, self.mem = int(needs.pop("cores", 1)), needs.pop("mem", None)
        self.on, self.after = needs.pop("on", None), [a for a in needs.pop("after", "").split(",") if a]
        self.holds = {k: int(v) for k, v in (h.split(":") for h in needs.pop("holds", "").split(",") if h)}
        self.guess = float(needs.pop("minutes", 1)) * 60
        if needs:
            sys.exit(f"share: {self.name}: nothing is called {', '.join(needs)}")
        self.came = self.where = None
        self.tail = 0


def read_list(name, arguments):
    if name == "-":
        text = sys.stdin.read()
    else:
        path = next((p for p in (name, os.path.join(ROOT, "tools/lists", name), os.path.join(CONFIG, name)) if os.path.isfile(p)), None)
        if not path:
            sys.exit(f"share: no list {name} here, in tools/lists or in {CONFIG}")
        if os.access(path, os.X_OK):
            said = subprocess.run([os.path.abspath(path), *arguments], cwd=ROOT, stdout=subprocess.PIPE, text=True)
            if said.returncode:
                sys.exit(f"share: {path} ended badly")
            text = said.stdout
        else:
            text = open(path).read()
            for k, a in enumerate(arguments, 1):
                text = text.replace(f"${k}", a)
    before, built, jobs = [], [], []
    for line in text.split("\n"):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("before ::"):
            before.append(line[9:].strip())
        elif line.startswith("built ::"):
            built += line[8:].split()
        else:
            jobs.append(Job(line))
    names = [j.name for j in jobs]
    for j in jobs:
        if names.count(j.name) > 1:
            sys.exit(f"share: two jobs are called {j.name}")
        for a in j.after:
            if a not in names:
                sys.exit(f"share: {j.name} comes after {a}, which isn't in the list")
    return before, built, jobs


class Slots:
    """The cores of every computer, each a file here that whoever has the core holds a lock
    on: let go of by itself if this is stopped. What's in the file: the memory its job is
    held to need, and when it should be done."""

    def __init__(self, low):
        self.folder, self.low = os.path.join(CACHE, "slots"), low
        os.makedirs(self.folder, exist_ok=True)
        self.turn = open(os.path.join(self.folder, "turn"), "w")
        self.waiting = None

    def look(self, c):
        """(files of free cores, now held; memory in use; when the others should be free)"""
        free, memory, busy = [], 0, []
        for k in range(c.cores):
            f = open(os.path.join(self.folder, f"{c.name}.{k}"), "a+")
            try:
                fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
                free.append(f)
            except OSError:
                f.seek(0)
                try:
                    said = json.loads(f.read())
                    memory += said["mb"]
                    busy.append(said["until"])
                except (ValueError, KeyError):
                    busy.append(time.time() + 30)
                f.close()
        return free, memory, busy

    def take(self, files, mb, until):
        for f in files:
            f.truncate(0)
            f.write(json.dumps({"mb": mb / len(files), "until": until}))
            f.flush()

    def give_way(self):
        """Whether someone not `--low` is waiting for a core."""
        if not self.low:
            return False
        with open(os.path.join(self.folder, "waiting"), "a") as f:
            try:
                fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
                return False
            except OSError:
                return True

    def wait(self, yes):
        if self.low:
            return
        if yes and not self.waiting:
            self.waiting = open(os.path.join(self.folder, "waiting"), "a")
            fcntl.flock(self.waiting, fcntl.LOCK_SH)
        elif not yes and self.waiting:
            self.waiting.close()
            self.waiting = None


class Times:
    """What each job took on each computer the last time, and the memory it came to."""

    def __init__(self, all_of):
        self.file, self.computers = os.path.join(CACHE, "times.json"), all_of
        try:
            self.said = json.load(open(self.file))
        except (OSError, ValueError):
            self.said = {}

    def seconds(self, job, c):
        known = self.said.get(job.name, {})
        if c.name in known:
            return known[c.name][0]
        for other in self.computers:
            if other.name in known:
                return known[other.name][0] * other.speed / c.speed
        return job.guess / c.speed

    def mb(self, job):
        known = [k[1] for k in self.said.get(job.name, {}).values()]
        return max(known) * 1.1 if known else int(job.mem or 300)

    def keep(self, job, c, seconds, mb):
        with open(self.file + ".lock", "w") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            try:
                self.said = json.load(open(self.file))
            except (OSError, ValueError):
                self.said = {}
            known = self.said.setdefault(job.name, {})
            if c.name in known and seconds < known[c.name][0] / 4:
                # (Most likely it had nothing to do this time, as a check that's remembered.)
                seconds, mb = known[c.name][0] * 0.7, max(mb, known[c.name][1])
            known[c.name] = [round(seconds, 1), mb]
            with open(self.file + ".new", "w") as f:
                json.dump(self.said, f, indent=0, sort_keys=True)
            os.replace(self.file + ".new", self.file)


def snapshot(lead, before, built):
    """A copy of the tree, that nobody else's jobs are in the middle of reading."""
    for command in before:
        print(f"here first: {command}", flush=True)
        if subprocess.run(["bash", "-c", command], cwd=ROOT).returncode:
            sys.exit("share: that failed, so nothing was started")
    base = os.path.join(lead.shared, "theos-share")
    os.makedirs(base, exist_ok=True)
    new = os.path.join(base, f"share.{os.getpid()}")
    with open(new, "w") as f:
        f.write(open(os.path.abspath(__file__)).read())
    os.replace(new, os.path.join(base, "share.py"))
    for k in range(1, 9):
        lock = open(os.path.join(base, f"tree-{k}.lock"), "a")
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            break
        except OSError:
            lock.close()
    else:
        sys.exit("share: eight lists are being done already")
    tree = os.path.join(base, f"tree-{k}")
    os.makedirs(tree, exist_ok=True)
    subprocess.run(["rsync", "-a", "--delete", *("--exclude=" + x for x in LEFT_OUT), ROOT + "/", tree + "/"], check=True)
    for path in built:
        if subprocess.run(["rsync", "-aR", "--delete", "./" + path, tree + "/"], cwd=ROOT).returncode:
            sys.exit(f"share: {path} isn't built")
    return f"theos-share/tree-{k}", lock


def chains(jobs):
    """How long what waits for each job takes after it, so that what holds most up is first."""
    by = {j.name: j for j in jobs}

    def after(j, est):
        later = [k for k in jobs if j.name in k.after]
        return max((est(k) + after(k, est) for k in later), default=0)

    return by, after


def length(seconds):
    return f"{seconds:.0f} s" if seconds < 100 else f"{int(seconds) // 60} min {int(seconds) % 60} s"


def assign(waiting, state, can, times, order):
    """Each waiting job put where it would be done first, the longest first: [(job, computer,
    when it would start)], and when all would be done. `state`: computer -> when each of its
    cores is free; `can`: those that may be given jobs."""
    out, done = [], 0
    for j in order(waiting):
        best = None
        # (One that needs more memory than a computer has to give goes to one that has it.)
        roomy = [c for c in can if times.mb(j) <= c.memory]
        for c, free in state.items():
            if roomy and c not in roomy:
                continue
            if c not in can or j.cores > len(free) or (j.on and j.on != c.name and j.on not in c.good_for):
                continue
            start = sorted(free)[j.cores - 1]
            for other, n in j.holds.items():
                held = next((f for d, f in state.items() if d.name == other), None)
                start = max(start, sorted(held)[n - 1]) if held else start
            end = start + times.seconds(j, c)
            if best is None or end < best[0]:
                best = (end, c, start)
        if best:
            end, c, start = best
            for name, n in [(c.name, j.cores), *j.holds.items()]:
                free = next((f for d, f in state.items() if d.name == name), None)
                for _ in range(n if free else 0):
                    free.remove(min(free))
                    free.append(end)
            out.append((j, c, start))
            done = max(done, end)
    return out, done


def main():
    args, low, plan, only, out = sys.argv[1:], False, False, None, None
    while args and args[0].startswith("--"):
        a = args.pop(0)
        if a == "--one":
            return one()
        elif a == "--low":
            low = True
        elif a == "--plan":
            plan = True
        elif a == "--only":
            only = args.pop(0)
        elif a == "--out":
            out = os.path.abspath(args.pop(0))
        elif a == "--computers":
            for c in computers():
                print(f"{c.name}: {'there' if c.there() else 'away'}, {c.cores} cores, {c.memory} MB for jobs, speed {c.speed:g}, for: {' '.join(c.good_for) or 'anything'}")
            return 0
        else:
            sys.exit(__doc__)
    if not args:
        sys.exit(__doc__)
    os.makedirs(CACHE, exist_ok=True)
    name = os.path.basename(args[0]) if args[0] != "-" else "list"
    before, built, jobs = read_list(args[0], args[1:])
    everyone = computers()
    lead = next(c for c in everyone if not c.ssh)
    times = Times(everyone)
    _, after = chains(jobs)
    quickest = lambda j: min(times.seconds(j, c) for c in everyone)
    order = lambda some: sorted(some, key=lambda j: -(quickest(j) + after(j, quickest)))
    mine = [c for c in everyone if only in (None, c.name)]
    if plan:
        where, done = assign(jobs, {c: [0] * c.cores for c in everyone}, mine, times, order)
        for j, c, start in where:
            print(f"{length(start):>12}  {c.name:<14} {j.name}  ({length(times.seconds(j, c))}{', after ' + ', '.join(j.after) if j.after else ''})")
        print(f"{len(jobs)} jobs, about {length(done)} (not counting what waits for what)")
        return 0
    tree, tree_lock = snapshot(lead, before, built)
    for c in mine:
        if not c.there():
            c.away = time.time()
            print(f"{c.name} is away; the others do its share", flush=True)
    out = out or os.path.join(ROOT, "target/share", name)
    os.makedirs(out, exist_ok=True)
    for old in os.listdir(out):
        if old.endswith(".txt"):
            os.unlink(os.path.join(out, old))
    for old in os.listdir(os.path.join(lead.shared, "theos-share")):
        if old.startswith("out-") and not os.path.exists("/proc/" + old[4:]):
            subprocess.run(["rm", "-rf", os.path.join(lead.shared, "theos-share", old)])
    outs = f"theos-share/out-{os.getpid()}"
    os.makedirs(os.path.join(lead.shared, outs), exist_ok=True)
    slots, running, began = Slots(low), {}, time.time()
    changed = threading.Event()
    used = {c.name: [0, 0.0] for c in mine}
    waiting, bad = list(jobs), []

    def watch(p):
        said = p.stdout.read()
        err = p.stderr.read()
        p.wait()
        p.said = (said.strip().split("\n")[-1], err)
        changed.set()

    def ended(j, p, c):
        try:
            return json.loads(p.said[0])
        except ValueError:
            # (Only the way to another computer fails so; here it's the job's own end.)
            return None if c.ssh else {"code": -1, "seconds": time.time() - j.began, "mb": 0}

    try:
        while waiting or running:
            for j, (p, c, files) in list(running.items()):
                if not hasattr(p, "said"):
                    continue
                del running[j]
                for f in files:
                    f.close()
                came = ended(j, p, c)
                if came is None:
                    c.away = time.time()
                    waiting.append(j)
                    print(f"{c.name} went away in the middle of {j.name} ({p.said[1].strip()[-100:]}); it goes back in the list", flush=True)
                    continue
                text = os.path.join(out, j.name + ".txt")
                try:
                    os.replace(os.path.join(lead.shared, outs, j.name + ".txt"), text)
                except OSError:
                    open(text, "w").close()
                j.came, j.where = came["code"], c.name
                used[c.name][0] += 1
                used[c.name][1] += came["seconds"] * j.cores
                if came["code"] == 0:
                    times.keep(j, c, came["seconds"], came["mb"])
                else:
                    bad.append(j)
                left = len(waiting) + len(running)
                print(f"{'ok    ' if came['code'] == 0 else 'FAILED'} {j.name}  ({c.name}, {length(came['seconds'])}, {came['mb']} MB; {left} left)", flush=True)
            for j in [j for j in waiting if any(b.name in j.after for b in bad)]:
                waiting.remove(j)
                j.came = "not done"
                bad.append(j)
                print(f"not done: {j.name} (what it comes after failed)", flush=True)
            for c in mine:
                if c.away and time.time() - c.away > 60:
                    c.away = None if c.there() else time.time()
            passed = {j.name for j in jobs if j.came == 0}
            ready = [j for j in waiting if all(a in passed for a in j.after)]
            if ready and not slots.give_way():
                # One list at a time looks for free cores, or two would each see half.
                fcntl.flock(slots.turn, fcntl.LOCK_EX)
                now, free, memory, state = time.time(), {}, {}, {}
                for c in everyone:
                    if c.away:
                        continue
                    free[c.name], memory[c.name], busy = slots.look(c)
                    state[c] = [now] * len(free[c.name]) + [max(b, now + 5) for b in busy]
                nobody = [j for j in ready if not assign([j], {c: [0] * c.cores for c in everyone}, mine, times, order)[0]]
                for j in nobody:
                    waiting.remove(j)
                    j.came = "not done"
                    bad.append(j)
                    print(f"not done: {j.name} (none of these computers can)", flush=True)
                for j, c, start in assign([j for j in ready if j not in nobody], state, mine, times, order)[0]:
                    mb = times.mb(j)
                    if start > now or len(free[c.name]) < j.cores or any(len(free.get(h, [])) < n for h, n in j.holds.items()):
                        continue
                    # (One too big for what's left waits; alone, anything may be tried.)
                    if memory[c.name] + mb > c.memory and len(free[c.name]) < c.cores:
                        continue
                    files = [free[c.name].pop() for _ in range(j.cores)]
                    held = [free[h].pop() for h, n in j.holds.items() for _ in range(n)]
                    slots.take(files, mb, now + times.seconds(j, c))
                    slots.take(held, 300, now + times.seconds(j, c)) if held else None
                    memory[c.name] += mb
                    env = {"TREE": os.path.join(c.shared, tree), "SHARED": c.shared, "COMPUTER": c.name, "CORES": str(j.cores), "BRAVOTEST_HOME": os.path.join(c.shared, tree, "tools/bravotest")}
                    j.began = now
                    p = c.start({"command": j.command, "env": env, "out": os.path.join(c.shared, outs, j.name + ".txt")})
                    threading.Thread(target=watch, args=(p,), daemon=True).start()
                    running[j] = (p, c, files + held)
                    waiting.remove(j)
                for some in free.values():
                    for f in some:
                        f.close()
                fcntl.flock(slots.turn, fcntl.LOCK_UN)
            slots.wait(any(j in waiting for j in ready))
            if running or waiting:
                changed.wait(2 if not low else 5)
                changed.clear()
    except KeyboardInterrupt:
        sys.exit("share: stopped")
    finally:
        # (Its input ending is what tells a job, there or here, to stop.)
        for p, _, _ in running.values():
            p.stdin.close()
        for p, _, _ in running.values():
            p.wait()
        subprocess.run(["rm", "-rf", os.path.join(lead.shared, outs)])
    took, lines = time.time() - began, []
    for j in bad:
        text = os.path.join(out, j.name + ".txt")
        said = open(text, errors="replace").read().split("\n") if os.path.exists(text) else []
        which = [k for k, l in enumerate(said) if l.startswith("FAIL")]
        print(f"\n--- {j.name}: {j.came if isinstance(j.came, str) else 'ended with ' + str(j.came)}" + (f" ({text})" if said else ""))
        show = [l for k in which[:8] for l in said[k:k + 6]] if which else said[-15:]
        print("\n".join(l[:300] for l in show))
    checks = failed = found = planted = 0
    for j in jobs:
        try:
            for line in open(os.path.join(out, j.name + ".txt"), errors="replace"):
                checks += line.startswith(("ok ", "FAIL"))
                failed += line.startswith("FAIL")
                # (Mistakes planted: added up, and those not found shown here, as the folder is
                # emptied when the next list of this name starts.)
                if line.startswith("not found: "):
                    print(f"{j.name}: {line.rstrip()[:300]}")
                elif sums := re.match(r"(\d+) of (\d+) mistakes found", line):
                    found, planted = found + int(sums[1]), planted + int(sums[2])
        except OSError:
            pass
    shares = "; ".join(f"{n}: {k} jobs, {length(s)} of one core" for n, (k, s) in used.items())
    print(f"\n{len(jobs)} jobs in {length(took)}, {len(bad)} failed" + (f"; {checks} checks, {failed} failed" if checks else "") + (f"; {found} of {planted} mistakes found" if planted else "") + f" ({shares})")
    return 1 if bad or failed else 0


if __name__ == "__main__":
    sys.exit(main())
