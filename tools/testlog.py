#!/usr/bin/env python3
"""What a test of Theos on a real computer did, read out of the log it left on its stick.

Usage: tools/testlog.py LOG [LOG ...]      (THEOSLOG.TXT, LASTLOG.TXT, a test's serial.log)

Says, for each log: which Theos it was and on what, how long it ran, each app that was opened
(how long to its first picture, how it ended), what was pressed and where, every song and
video that was played and how that went (how long to the first sound or picture, pauses and
jumps, whether the sound ran dry or pictures came late), the songs and videos that couldn't
be played, the marks the person testing made (F12, then M) with what led up to each and
where the picture of the screen taken with it is (MARK01.PNG..., beside the log), the
lines that say something went wrong, and the longest waits. A log from before lines had the
time in front of them is read too; what needs the times is then left out.
"""
import os
import re
import sys
from collections import Counter

STAMP = re.compile(r"^ {0,5}(\d+)\.(\d{3}) (.*)$")
WRONG = re.compile(
    r"KERNEL PANIC|stopped: |guard: .* stopped|didn't answer|RAN DRY|the sound ran dry|NO PICTURE|can't |couldn't |Couldn't |"
    r"\bfail|\bFAIL|\berror|Damaged|not ready in time [1-9]|no longer in the log"
)
# Said in every log, wrong or not.
USUAL = re.compile(r"can't be read \(access denied\)|nvidia: |failover|error correction|errors? so far: 0|: 0 can't be played|not ready in time 0 times")


def clock(seconds):
    m, s = divmod(int(seconds), 60)
    return "%d:%02d" % (m, s)


def read(path):
    """The log's lines as (seconds or None, text)."""
    out = []
    for raw in open(path, "rb").read().decode("utf-8", "replace").splitlines():
        m = STAMP.match(raw)
        if m:
            out.append((int(m.group(1)) + int(m.group(2)) / 1000, m.group(3)))
        elif raw.strip():
            out.append((None, raw.strip()))
    return out


def digest(path):
    lines = read(path)
    texts = [t for _, t in lines]
    times = [s for s, _ in lines if s is not None]
    at = lambda k: "" if lines[k][0] is None else clock(lines[k][0] - times[0]) + "  "
    find = lambda pat: [(k, re.search(pat, t)) for k, t in enumerate(texts) if re.search(pat, t)]

    print("== %s: %d lines%s" % (path, len(lines), ", %s from its first line to its last" % clock(times[-1] - times[0]) if times else " (no times on its lines: an older Theos)"))
    for pat in (r"theos: kernel entered.*", r"theos: started by .*", r"theos: started in .*", r"smbios: \S.*", r"log: \d+ KB said.*"):
        for k, m in find(pat)[:1]:
            print("   " + m.group(0)[:150])

    print("\n-- Apps opened")
    for k, m in find(r"user: (.+) showed its first picture (\d+) ms"):
        name = m.group(1)
        end = next((t for t in texts[k:] if re.search(r"user: %s (closed|stopped)" % re.escape(name), t)), None)
        how = "still open at the log's end"
        if end:
            ran = re.search(r"(\d+) ms in all", end)
            how = ("STOPPED: " + end) if " stopped" in end else "closed" + (", having worked for %s s" % (int(ran.group(1)) // 1000) if ran else "")
        print("   %s%s: first picture after %s ms%s; %s" % (at(k), name, m.group(2), "  <-- slow" if int(m.group(2)) > 2000 else "", how))

    clicks = find(r"theos: click at (\d+),(\d+)(?:: (.*))?")
    on = Counter(re.sub(r", at \d+,\d+ of its \d+x\d+", "", m.group(3)) if m.group(3) else "(this Theos didn't say what)" for _, m in clicks)
    print("\n-- %d clicks%s" % (len(clicks), ": " + ", ".join("%d on %s" % (n, w) for w, n in on.most_common(12)) if clicks else ""))

    for app, found in (("music", "songs"), ("videos", "videos")):
        said = [(k, t.split(app + ": ", 1)[1]) for k, t in enumerate(texts) if (app + ": ") in t and not t.startswith("theos:")]
        if not said:
            continue
        print("\n-- %s" % app.capitalize())
        for k, t in said:
            if re.match(r"\d+ %s found|\d+ songs looked into|\d+ pictures remembered" % found, t):
                print("   %s%s" % (at(k), t[:230]))
        looked = [t for _, t in said if " looked into in " in t]
        if looked:
            took = [int(re.search(r"looked into in (\d+) ms", t).group(1)) for t in looked]
            print("   %d videos looked into for their pictures: %d ms each on average, %d ms the slowest" % (len(looked), sum(took) // len(took), max(took)))
        bad = [t for _, t in said if re.search(r"can't be (played|opened|shown)|NO PICTURE|can't (play|open)", t) and " looked into (" not in t]
        for t in bad:
            print("   NOT PLAYABLE: " + t[:220])
        played = 0
        for k, t in said:
            if t.startswith("playing \""):
                played += 1
                print("   %s%s" % (at(k), t[:200]))
            elif re.match(r"(its first sound|the picture for|paused|playing (again|from)|went to|left |closed |played to|the sound ran dry|full screen|carrying on|speed )", t):
                print("   %s    %s" % (at(k), t[:200]))
        stats = [re.search(r"last 10 s: (\d+) pictures.* (\d+) late ticks", t) for _, t in said]
        stats = [m for m in stats if m]
        if stats:
            print("   while playing: %d pictures in %d s, a picture not ready in time %d times" % (sum(int(m.group(1)) for m in stats), 10 * len(stats), sum(int(m.group(2)) for m in stats)))
        if not played:
            print("   (nothing was played)")

    marks = find(r"theos: MARK (\d+)")
    print("\n-- Marks made by the person testing (F12, then M): %s" % (len(marks) or "none"))
    seen = set()
    for k, m in marks:
        # (A mark's second line says where its picture of the screen went.)
        if m.group(1) in seen:
            continue
        seen.add(m.group(1))
        picture = os.path.join(os.path.dirname(path) or ".", "MARK%02d.PNG" % int(m.group(1)))
        print("   %sMARK %s%s; before it:" % (at(k), m.group(1), ", the screen as it was: " + picture if os.path.exists(picture) else " (no picture of the screen beside this log)"))
        for j in range(max(0, k - 12), k):
            print("        %s%s" % (at(j), texts[j][:170]))

    wrong = Counter(re.sub(r"\d+", "N", t)[:200] for t in texts if WRONG.search(t) and not USUAL.search(t))
    print("\n-- Lines that may say something went wrong: %s" % (len(wrong) or "none"))
    for t, n in wrong.most_common(40):
        print("   %s%s" % ("%d x " % n if n > 1 else "", t))

    busy = sorted(((int(m.group(1)), k) for k, m in find(r"feel: busy for (\d+) ms")), reverse=True)[:6]
    if busy:
        print("\n-- The longest times Theos didn't look at the keys or the pointer")
        for ms, k in busy:
            print("   %s%s" % (at(k), texts[k][6:150]))
    print()


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    for p in sys.argv[1:]:
        digest(p)
