# Sharing work between computers

How a long list of work on Theos is spread over the computers there are, so that none
waits for another. Written for whoever does the work next, a person or an AI: follow it as
it stands. (Asked for by Theos's owner on 31 December 2026: "see if there is a better
option for splitting the work between the pis for larger lists of work and if that can be
documented for automation next time".)

## The tool

`tools/share.py LIST` does a list of jobs on every computer at once. Each free core takes
the job it should have next; nobody decides beforehand what goes where.

    tools/share.py suite                 the whole of bravotest
    tools/share.py compiler lines,quick  the compiler's checks (or some of their pieces)
    tools/share.py --low plant compiler_arm 200 compiler COMPILER_ONLY=asm
                                         200 planted mistakes, giving way to anything else
    ... PLANT_THEN=COMPILER_FILES=all    those a quick check doesn't find tried once more
                                         with a larger one
    ... PLANT_LINES=40-60,112            only in those of its lines: new work in an old file
    tools/share.py questions             what the parts' checks ask them noted, for the
                                         questions asked on Theos (`bravotest questions make`)
    tools/share.py learn exfat media     mistakes planted in those parts (none named: all), and
                                         which of the noted questions notice each: what
                                         `questions make` picks by. WHAT=rest: how many of
                                         other mistakes the picked ones notice
    tools/share.py --plan suite          what would go where, and about how long
    tools/share.py --computers           who is there

What it does by itself:

- **A copy first.** The jobs run in a copy of the tree made as it starts
  (`theos-share/tree-N` in the shared folder). The tree itself can be changed straight
  away: the next piece is written while the last one is checked.
- **Built once.** A list's `before ::` line builds the tool on the computer it's started
  from; the others run that same file. It learns where its tree is from `BRAVOTEST_HOME`.
- **Who does what** goes by what each job took on each computer the last time
  (`~/.cache/theos-share/times.json`). The longest go first, and a slow computer isn't given
  a job that everyone would then wait for. Memory is looked after the same way.
- **Several lists at once.** A core is never given to two jobs, whichever list they're
  from. A list started with `--low` takes a core only when no other list is waiting.
- **A computer that goes away** has its jobs done by the others. One that's stopped leaves
  nothing running anywhere.
- **The answer** is the last line: jobs, failures, checks, and each computer's share; for
  planted mistakes, how many were found, with those that weren't listed above it. Each job's
  own words are in `target/share/LIST/NAME.txt`, until the next list of that name starts;
  what failed is shown again at the end. It ends with 0 only if everything passed.

Measured on 31 December 2026: the whole suite, 30 jobs of 2,318 checks, in 12 minutes 8
seconds on both Pis, where the Pi 5 alone took 16 and one core of it takes 56. The gain is
that much and no more because a core of the Pi 4 does under half the work of one of the
Pi 5's: together they're as quick as six of the Pi 5's cores. (86 minutes of work were
handed out, 44 on one and 42 on the other, so both were busy nearly to the end.) What's
gained besides: the computer the work is written on can be given something else to do.

The computers are named in `~/.config/theos-share/computers` on the one it's started from
(with no such file, that one alone does everything):

    [NAME]
    ssh = NAME             how to reach it (left out: this computer)
    shared = /mnt/raid     where it sees the folder they all share
    cores = 4
    memory = 2600          MB its jobs may need together
    speed = 1              how fast one core is beside the slowest's
    for = pc stick         what it's the one for (`on=pc` in a list)

A list is a text file, a job a line, in `tools/lists/` (or `~/.config/theos-share/`); one
that's a program prints its lines. `tools/share.py` says the form at its top. A new kind of
work gets a list of its own there, not a script that says which computer does what.

## Laying out a long plan

1. **Cut it into pieces that are each shown right by a check**, and say for each what has to
   be done before it. Pieces that need nothing of each other can be checked side by side.
2. **Writing never waits for checking.** For each piece:
   write it; try the quick check by hand (seconds); start its full list; start its planted
   mistakes with `--low`; begin the next piece at once. What the lists find is mended when
   they say it, before anything new is built on that piece.
3. **One thing at a time on the computer the work is written on: the builds.** A build of the
   kernel or of a tool takes all its cores and most of its memory. Lists leave room for that
   if they're started after it, not before.
4. **What only one computer can do is said in the list** (`on=`), and nothing else is. The
   signing keys, the releases and the stick are only ever on the computer that has them.
5. **Before a push**: the suite, then the test machine on both kinds of processor. Before a
   stick: the push.
6. **Write down what each piece took** in docs/development.md, with the tool's last line.

## What goes where best

| Work | Where |
|---|---|
| Writing, reading, small tries | the quickest computer |
| Building the kernel, the apps, the tools | the quickest; one at a time |
| The suite, the compiler's checks, planted mistakes | shared, by the tool |
| The emulated PC's own tests | the other one, while this one builds or writes |
| A release, the stick | the one with the keys |
