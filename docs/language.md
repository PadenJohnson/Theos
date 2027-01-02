# Bravo: a language for Theos apps

**Status (14 December 2026): the language is built, and Theos has it.** Its reader, its
formatter, its checker and an interpreter are in `src/bravo`; **Bravo** (in the Applications
menu's More folder) is where programs are written, checked and run, and the **Terminal**
runs them too. A program can show words and ask for an answer to be typed; with its
sub-languages it can draw pictures, move things and be steered by the keys and the pointer
(`graphics`), keep things from one run to the next in a folder of its own (`store`), tell
the date and the time (`time`) and play notes (`sound`). A program can be put in the
Applications menu and runs there in a window of its own; and a program can be an **app**:
what it remembers, and a window of labels, buttons, lines to type on and boxes to tick,
described in terms of it. A program can be in several files, ask questions of its lists,
and have functions that work on a list of anything. What's done, what's measured and what
comes next are at the end.

This document is the language's rules in full, why they are as they are, and how it's
built. **The guide for people writing programs is [bravo-guide.md](bravo-guide.md)**: the
same text Bravo's Help button shows on Theos, with every word of the language in a line
of its own.

(It was first asked for as "D"; that has been another language's name since 2001. A and C
were taken too.)

## Why

Every Theos app is written in Rust on another computer and built into the image. Nobody can
write a program on Theos itself, and Rust asks a lot of whoever writes one. Bravo is to be
the language apps for Theos are written in:

- **simple to read and write**: it reads like plain instructions, in the line of BASIC and
  Pascal, which fits Theos's idea (the most advanced, yet acceptable to people remembering
  the past);
- **safe by design**: a program can't corrupt memory, use something that isn't there, or
  do anything Theos didn't hand it;
- **usable on Theos itself**: it's part of Theos, programs are files in Theos storage,
  written and run there;
- **able to match C and Rust later**: nothing in it stands in the way of compiling it to
  machine code as good as theirs;
- **ready for drag and drop**: a program is built of pieces a visual builder can show as
  blocks and screens, the same file seen another way.

It doesn't replace Rust inside Theos: the kernel, the drivers and the engines stay as they
are, and Bravo programs will call them.

## A program

This runs today (it's `tools/bravotest/tests/run/shopping.bravo`):

```
-- A shopping list: what's still to buy, and what it will cost.

record Item
    name: text
    price: number
    count: whole = 1
    bought: truth = false
end

function cost(items: list of Item) returns number
    var sum = 0.0
    for each item in items
        if not item.bought then
            sum = sum + item.price * item.count
        end
    end
    return sum
end

function cheapest(items: list of Item) returns maybe Item
    var best: maybe Item = nothing
    for each item in items
        if have b = best then
            if item.price < b.price then
                best = item
            end
        else
            best = item
        end
    end
    return best
end

function mark_bought(change items: list of Item, name: text) can fail
    for each change item in items
        if item.name is name then
            item.bought = true
            return
        end
    end
    fail "there's no {name} on the list"
end

function main()
    var shopping = [
        Item(name: "Milk", price: 1.25, count: 2),
        Item(name: "Bread", price: 2.4),
        Item(name: "Eggs", price: 0.35, count: 6),
    ]
    show "To pay: {cost(shopping)}"

    try mark_bought(change shopping, "Bread") else
        show "Couldn't: {problem}"
    end
    try mark_bought(change shopping, "Jam") else
        show "Couldn't: {problem}"
    end
    show "To pay: {cost(shopping)}"

    if have item = cheapest(shopping) then
        show "The cheapest is {item.name}"
    end
end
```

It shows:

```
To pay: 7
Couldn't: there's no Jam on the list
To pay: 4.6
The cheapest is Eggs
```

## The language

A program is a file (or several: `use "name"`) of **records**, **choices**, **functions**
and `let`s, in any order. It starts at `function main()`; or it's an app, which has a window in place of a `main`
(below, "Apps").

### How it's written

- One statement to a line. A line carries on to the next inside brackets, and after a sign
  or word that needs something after it (`+`, `&`, `and`, a comma...).
- Blocks open with a word (`function`, `if ... then`, `for each`, `while`, `repeat`, `when`,
  `try ... else`) and close with `end`. How far in a line stands means nothing.
- `--` starts a comment, to the end of the line.
- A name starts with a small letter; a record's or choice's name with a capital.
- Bravo's own words can't be names: `and change choice div each else end fail false for
  function have if in is leave let maybe mod not nothing of or record repeat return returns
  show skip then true try use var when while`. (`from`, `to`, `step`, `times`, `list`, `table`
  and `can` only mean something in their own places, and can be names. So can an app's
  words: `app`, `state` and `window` at a line's start outside the functions, `fresh`
  before a name in a `state`, and inside a
  window `column`, `row`, `label`, `button`, `field`, `tick`, `space`, `does`, `into`,
  `size`, `by`; and `where`, `sort by` and `select` in a question asked of a list, and
  `any` before a type's name.)

### Values and their types

| Type | What it is | Written |
|---|---|---|
| `whole` | a whole number (64 bits) | `42`, `-7`, `1_000_000`, `0xff` |
| `number` | a number with a fraction (64-bit floating point) | `2.5`, `1e9` |
| `truth` | yes or no | `true`, `false` |
| `text` | words | `"Hello, {name}!"` |
| `list of T` | things in order, counted from 1 | `[1, 2, 3]`, `[]` |
| `list of byte` | whole numbers from 0 to 255, kept a byte each (`byte` is only a list's items: a byte by itself is a `whole`) | `[255, 0, 7]` |
| `list of int16`, `list of int32` | whole numbers from -32768 to 32767 kept two bytes each, and from -2147483648 to 2147483647 kept four bytes each (likewise only a list's items) | `[-1, 30000]` |
| `table of K to V` | a value for each key (keys are `whole` or `text`) | `["Ann": 31]`, `[:]` |
| `maybe T` | a `T`, or nothing | `nothing`, or any `T` |
| a record | things with names | `Item(name: "Milk", price: 1.25)` |
| a choice | one of several cases | `circle(2.5)`, `dot` |

`let` names a value that stays; `var` one that changes. The type is worked out from the
value, or written when the value doesn't say (`var best: maybe Item = nothing`,
`let none: list of whole = []`). Parameters and a record's fields always say theirs.

Nothing turns into something else silently, with one exception: a whole number where a
number is wanted becomes one (`price * count`). The other way round is asked for by name:
`round(x)`, `floor(x)`, `ceiling(x)`.

Inside a text, `{...}` holds anything to be worked out and put there. `\n`, `\t`, `\r`,
`\"`, `\\` and `\{` are a new line, a tab, a carriage return (which files from elsewhere
end their lines with before the new line), a quote, a backslash and a brace.

### Signs

| | |
|---|---|
| `+` `-` `*` | sums, on two wholes or two numbers |
| `/` | division: always gives a number (`7 / 2` is `3.5`) |
| `div` `mod` | whole division, rounding down, and what's left (`7 div 2` is `3`, `7 mod 2` is `1`) |
| `&` | joins two texts, or two lists of the same kind of thing (the second's items after the first's) |
| `is` `is not` | the same, or not: on anything, through and through |
| `<` `<=` `>` `>=` | on two wholes, two numbers or two texts |
| `and` `or` `not` | on truths |
| `or else` | a maybe's value, or a fallback: `find(names, "Ann") or else 0` |

`=` only ever sets something; it never compares. (`==` and `!=` are turned down with a
sentence saying to write `is` and `is not`.)

### Statements

```
let name = value                     var name = value
place = value                        -- a variable, a field, an item: basket.items[2].count = 3
show value

if condition then ... else if ... then ... else ... end
if have x = something_that_might_be_nothing then ... else ... end
when value
    is case(a, b)
        ...
    is other, another
        ...
    else
        ...
end

while condition ... end
repeat 10 times ... end
for i from 1 to 10 step 2 ... end
for each item in list ... end
for each key, value in table ... end
for each change item in list ... end    -- changes the list's items in place
leave                                    -- out of the loop
skip                                     -- on to the loop's next round

return value
fail "why"
try call(...) else ... end

together                                 -- several things at once (below)
    patrol(guard)
    let answer = work_out(numbers)
end
```

`when` takes a choice, a whole number, a text or a truth, and must answer every case: all of
a choice's, or an `else`. A case's `(a, b)` names what the case holds.

### Several things at once

```
together
    patrol(guard)
    count_down(60)
    let name = ask_who()
end
show "Hello, {name}"
```

Each line under `together` is a call of one of the program's own functions. They're all
started, and the block is over when every one of them is. A line can name what its call
gives back (`let name = ...`), and the name is there after the `end`; no line can use
another's, since none of them is done until all are.

What's started this way is a **task**. Tasks take turns: one runs until it comes to a word
that waits, then the next has its turn, and so on round. The words that wait are `wait`,
`next_frame`, `ask`, and `note` when the line of notes is full. So:

- there's never an instant at which two tasks are both part way through changing
  something, nothing to lock, and a program does the same thing every time it's run;
- a wait in one task doesn't hold the others up: `wait(2)` in one and `wait(3)` in another
  are both over after three seconds, not five;
- a frame belongs to all of them: each task that draws ends its turn with `next_frame()`,
  the picture is shown once they all have, and they all go on at the next frame;
- a task that never comes to such a word (a long sum) runs to its end before the others
  go on; unless every task under the `together` only works values out, when each is given
  a core of its own (next).

A task is handed values, as any function is, and each task's variables are its own. What
tasks share is what the whole program shares: a game's world, the paper, what's kept, the
sound. That is how they work together: one moves the guard, and another, drawing the
world, shows him moved.

A task can start tasks of its own (it goes on when those are done). Something that goes
wrong in any task stops the whole program, with the line, as always. Not yet: a function
that `can fail` can't be started this way (start one that deals with the failure), nor one
that's handed something to `change`; and a program can have a thousand tasks going at once.

### Work on every core

There are no words for this: Bravo does it. A processor has several cores, each able to
work while the others do, and some work can be shared out over them without anything
coming out differently. That is work that **only works values out**. A function does if
it's handed values and gives one back and that's all: it changes nothing it's handed (no
`change`), shows nothing, asks nothing, draws nothing, keeps nothing, waits for nothing,
uses no number at random, starts no tasks, and calls only functions of which the same is
true. What it gives depends on what it's handed and on nothing else, so it makes no
difference which core works it out, when, or how often.

Two things are shared out:

- **A question asked of a list** (`from x in list where ... sort by ... select ...`) whose
  parts only work values out and change none of the function's variables, when there's
  enough of it: at least thirty-two items, and enough to work out for each that the whole
  is more than waking the other cores costs. Each core takes the next run of items that's
  left and answers for those; the answers are put together in the list's order.
- **Tasks under `together`** when each is a function that only works values out. A little
  of each is done first (what's quickly done isn't worth a core); those still going are
  then each carried on by a core of its own, all at once, in place of taking turns.

What comes out is exactly what one core gives: the same answers in the same order, and if
something goes wrong for the thousandth item (a sum divided by zero), the same sentence
about the same line, said about the first item in the list that goes wrong. Whoever runs
the program is still asked about memory and whether to carry on, many times a second, so
a window stays awake and Stop works. A program can't tell how many cores it ran on, which
is why this needs no words and can't put a mistake into a program that was right.

Not shared out: a loop. Each round of a loop may change what the next one sees, so its
rounds can't be done at once; where each item is worked on by itself, a question says so.
(A loop that changes each item of a list in place, `for each change`, touching nothing
else, could be shared out too. It isn't yet.)

### Records and choices

```
record Point
    x: number
    y: number = 0          -- a field can have a value it starts with
end

choice Shape
    circle(radius: number)
    box(wide: number, tall: number)
    dot
end
```

A record is made with its fields' names, `Point(x: 1.5)`; a case with what it holds in
order, `box(2, 3)`. A record or choice can hold itself only through a list or a table (a
folder's `inside: list of Folder`).

### Functions

```
function name(a: whole, change b: list of text) returns number can fail
```

A function looks at what it's given. To change the caller's variable, the parameter says
`change`, and so does every call: `add(change names, "Ann")`. Nothing is ever changed that
the line doing it doesn't say is.

A function that might not be able to do what it's asked says `can fail`, and stops with
`fail "why"`. Whoever calls it has to answer, and there are three ways:

```
let n = try parse(line) else 0           -- a fallback value
try save(document) else                  -- or something to do about it;
    show "Couldn't save: {problem}"      -- `problem` is what the function said
end
let n = try parse(line)                  -- or pass it on (this function `can fail` too)
```

**A function for lists of anything** says `any` and a name where the type would be. The
name stands for whatever type the function is handed there, and is that type from then on:

```
function last_of(items: list of any T, fallback: T) returns T
    if count(items) is 0 then
        return fallback
    end
    return items[count(items)]
end

show last_of([3, 1, 4], 0)            -- 4
show last_of(["a", "b"], "none")      -- b
```

In the first call `T` is `whole`, in the second `text`, and the checker holds each call to
it: `last_of([3, 1, 4], "none")` is turned down, because the fallback isn't a whole number.
Inside the function, something of type `T` can be named, handed on, put in lists and
tables, shown, and compared with `is`; it can't be added up or put in order, since not
every type can. `any` goes only in a function's parameters (what's handed over is what
says what `T` is), and each name is introduced once.

### Questions asked of lists

```
let owing = from m in members where not m.paid sort by m.name
let names = from m in members select m.name
show sum(from o in orders where o.month is 12 select o.price)
```

`from m in members` goes through the list, each item in turn being `m`. `where` keeps the
ones it's true of; `sort by` puts them in the order of what it gives (a whole number, a
number or a text; those it gives the same for stay as they stood); `select` says what to
make of each, and without it the answer is the items themselves. All three are optional,
and come in that order. The answer is a list like any other, so it can be counted, gone
through with `for each`, handed to a function, or asked another question. The list asked
isn't changed.

A long question goes in brackets, a part to a line:

```
let report = (
    from m in members
    where m.age >= 18 and not m.paid
    sort by m.owes
    select "{m.name} owes {m.owes}"
)
```

(For the other way round, `reverse(change answer)`.)

### A program in several files

```
use "shapes"
```

brings in another file of the program: `shapes.bravo`, beside the program's own file. Its
records, choices, functions and `let`s become the program's, as if they were written in
it. A file is brought in once however many of the program's files use it, and two files
may use each other.

A file that's used can have a `main` of its own, for trying it out by itself: a program
that uses the file doesn't get that `main`. A `use graphics` (or any sub-language) is its
own file's: a file that draws doesn't make `circle` mean drawing in the others. What's
wrong in a used file is said with the file's name ("shapes.bravo, line 4: ..."), and so is
where a program stopped. Two files of one program can't both have a function, a type or a
`let` of the same name. An app can use files; a file that is itself an app can't be used.

### What every program has

| | |
|---|---|
| Lists | `count`, `add(change l, x)`, `insert(change l, place, x)`, `remove(change l, place)`, `clear`, `contains`, `find` (a maybe: where), `first`, `last` (maybes), `sort`, `reverse`, `bytes(l)` (a list of whole numbers as a `list of byte`, each checked), `int16s(l)` and `int32s(l)` (as a `list of int16` or `list of int32`) |
| Tables | `count`, `t[key]` (a maybe), `t[key] = value`, `has`, `remove(change t, key)`, `keys`, `values`, `clear` |
| Texts | `count`, `upper`, `lower`, `trim`, `part(t, from, to)`, `split(t, by)`, `join(list, between)`, `contains`, `find`, `starts_with`, `ends_with`, `replace` |
| Numbers | `round`, `floor`, `ceiling`, `abs`, `min`, `max`, `sqrt`, `power`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan2`, `pi`, `random(low, high)` (a whole number from one to the other) |
| Turning one thing into another | `text(x)` from anything; `number(t)` and `whole(t)` from a text (maybes: not every text is a number); `number(w)` from a whole |
| Asking | `ask(question)`: the question is shown, the program waits, and what's typed in answer comes back as a text |
| What Copy keeps | `copy(words)` puts a text where Copy puts things, for Paste anywhere in Theos; `copied()` is the text that's there now (an empty one, if what's there isn't text) |

Numbers are shown to fifteen figures, so `0.1 + 0.2` shows as `0.3`.

```
let name = ask("What's your name?")
let age = whole(ask("And how old are you?")) or else 0
show "Hello, {name}. Next year you'll be {age + 1}."
```

In Bravo's editor the question appears under the program with a line to type the answer
on; in the Terminal it's typed where commands are. Enter ends the answer; the program
waits as long as that takes (Esc stops it instead). What comes back is always a text:
`whole` and `number` make a number of it, as maybes, because not everything typed is one.

## Apps: what it remembers, and its window

A program that begins `app "Name"` is an app. It has no `main`. It has a **state**, which
is what it remembers while it's open, and a **window**, which says what's on the screen in
terms of the state:

```
app "Tally"

state
    count: whole = 0
end

window "Tally" size 320 by 200
    column
        label "Count: {count}"
        row
            button "Add one" does
                count = count + 1
            end
            button "Start again" does
                count = 0
            end
        end
    end
end
```

The window isn't built once and then poked at. It's **described**, and Bravo carries the
description out again whenever something has been done: the person presses "Add one", what
the button `does` is done, the description is carried out afresh, and the label that says
`"Count: {count}"` says the new count. There's nothing to keep in step by hand, because
nothing on the screen has a life of its own; it all follows from the state.

| In a window | |
|---|---|
| `column` ... `end`, `row` ... `end` | what's between them, one under another or side by side |
| `label "words"` | words (as long as they like: they wrap) |
| `button "words" does` ... `end` | a button, and what pressing it does |
| `field "words" into name` | a line to type on, with those words beside it; `name` is a text in the state, and follows the typing letter by letter |
| `field "words" into name lines 8` | a box of so many lines to write in (2 to 40): its words over it, Enter starts a new line, the arrows go up and down, and what doesn't fit is scrolled to as it's typed |
| `slider "words" from 0 to 10 into name` | a knob on a line, slid between the two numbers; `name` is a number in the state, or a whole number (the knob then stops at whole numbers only) |
| `tick "words" into name` | a box to tick; `name` is a truth in the state |
| `space` | a little room |
| `pick words into name` | a list of words to pick one of; `name` is a whole number in the state: which is picked, counted from 1, and 0 for none |
| `every 2 seconds does` ... `end` | something done by the clock, for as long as the description comes to it |
| `canvas 300 by 200` ... `end` | a picture, drawn by the lines under it with the `graphics` words each time the window is described |
| ... `pressed x, y does` ... `end` | (before a canvas's `end`) what a press on it does; `x` and `y` are where, in the canvas's own dots |
| ... `dragged x, y does` ... | (after `pressed`, if there is one) what's done each time the pointer moves with the button still down, wherever it has got to (kept to the canvas's edge) |
| ... `released x, y does` ... | (after those) what's done when the button is let go |
| ... `scrolled x, y, steps does` ... | (last) what's done when the wheel turns with the pointer over the canvas: `x` and `y` are where, `steps` how many steps it turned, more than none down the page and fewer than none up it |
| `canvas fills` ... `end` | a canvas as big as the room the window has: all of the window's inside if it's the only thing there, or else as wide as the window and as tall as the other things leave. When the person makes the window bigger or smaller it's drawn again; `paper_wide()` and `paper_tall()` say how big it is as it's drawn, `room_wide()` and `room_tall()` anywhere else in the app. One to a window, and only in an app's first window |
| `closing does` ... `end` | what's done as the app's window is closed, before the app ends: what it has to keep, kept (Notes saves what was typed last). It has two seconds. Once, in an app's first window |
| `opened place does` ... `end` | what's done when Theos opens the app at one of its things: a note or a person the Applications menu's search found. `place` is a whole number, the thing's place in the app's list from 1 (the app keeps its list in the order Theos's search has it). Once, in an app's first window |
| `typed key does` ... `end` | what a key pressed in the window does. `key` is a text: the letter, figure or sign the key types (`"a"`, `"A"`, `"7"`, `"+"`), or the key's name: `"enter"`, `"backspace"`, `"delete"`, `"tab"`, `"esc"`, `"left"`, `"right"`, `"up"`, `"down"`, `"home"`, `"end"`; with Ctrl held, `"ctrl+c"` and the like. While a line to type on has the caret, the keys are that line's and not this. Once to a window |
| `menu "Name"` ... `end` | a menu on the bar along the window's top, with `item "words" does` ... `end` for each thing in it |
| `dialog "Title"` ... `end` | a window over the window, with what's between in it; while the description comes to it, only what's in it can be used |

Everything else in a description is ordinary Bravo, which is what makes it more than a
picture: `if` puts something on the screen only when it belongs there, `for each` and
`for ... from ... to` make a row for every item of a list, `let` names something worked out
on the way, and functions do the sums.

```
for i from 1 to count(items)
    row
        label items[i].name
        button "Remove" does
            remove(change items, i)
        end
    end
end
```

Each of those buttons removes its own item: what a button does can look at everything the
description had named when it came to the button (here `i`), as it was then.

The same goes for everything else that has a `does`: a menu's item, a clock, a press on a
canvas. And because these are part of the description, `if` works on them as on anything:

```
if running then
    every 0.5 seconds does
        seconds = seconds + 0.5
    end
end
if asking then
    dialog "A name for the picture"
        field "Name" into name
        button "Done" does
            asking = false
        end
    end
end
```

A clock that the description stops coming to stops; a dialog is up for as long as the
truth that brings the description to it is true, and what closes it is a button that makes
it false. Nothing is opened, closed, started or stopped by a word of its own.

**A canvas** is drawn afresh with the rest: the lines under `canvas` are ordinary Bravo
that may use every `graphics` word (and `draw()`, for a game's world), and they look at
the state as the rest of the description does. A press tells where; what a clock does can
ask which keys are down (`key("left")`), so a thing that moves by itself and is steered
needs nothing more:

```
canvas 300 by 200
    background(white)
    circle(x, 100, 10)
pressed px, py does
    x = px
end
every 0.02 seconds does
    if key("right") then
        x = x + 2
    end
end
```

**Who may change what.** The state is changed only by what a button does (and by the
typing and ticking that go `into` it). The description only looks: `count = count + 1`
among the labels is turned down by the checker, as is a button that tries to change one of
the description's own names. Functions don't see the state at all: a button hands them
what they need, and `change` marks what they're to change
(`add_item(change items, typed)`). So a function means the same in an app as anywhere
else, and what changes an app's state can always be found: it's in a `does`.

**What the state starts as** is said where it's declared, and can come from what was kept
last time: `items: list of Item = kept("items") or else []`. A button keeps it again
(`keep("items", items)`).

**As it was** (23 December 2026). An app that's opened from the Applications menu is as
it was when it was last used. Theos keeps what the state remembers: a moment after each
thing the person does (two seconds with nothing more done, so a line typed is written
once), and when the window is closed. When the app is opened again, each thing of the
state starts as it was instead of as the program says. So nothing a person did in an app
is lost by closing it, by the app going wrong, or by the power going: there is no "unsaved"
to lose. Saving, where an app has it, is giving something a name and a place.

- The state is kept as words, in the program's own folder beside what it `keep`s, as
  `As it was.txt`: a line for each thing, `name: value`, as `keep` writes a value. A person
  can read it, and mend it. No program can `keep`, read or `forget` anything under that
  name, and `file_names()` doesn't list it.
- It's read back by the names and types the program has *now*, and nothing in it is
  trusted. A thing whose words aren't a value of its type, or that isn't there, starts as
  the program says; a name the program no longer has is passed over; a thing that's
  damaged costs only itself. So a program can be changed, and the app still opens.
- What was kept never leaves an app unable to open. Things that are each a good value
  can still be something the program can't live with together (a number that says which
  item, of a list that's shorter now). So until the person has done something in an app
  that was opened as it was, a stop is put down to what it remembered: the program's own
  stop (an item that isn't there, a division by zero); one go that takes more steps than
  any app's does (two hundred million loop rounds and calls: it's stopped, with "this
  went on far longer than an app takes, with nothing done in it yet"); or its window
  closed on a go already a tenth as long as that. What it remembered is then **set
  aside**: written back as notes under lines that say why, where nothing reads it as the
  state, and forgotten, which puts a program's file in the Recycle bin (it can be read
  there, and taken out). The stop says so after its sentence, and the next time the app
  starts as it's written. A stop after the person's first doing is the program's own,
  and what was kept before it stays.
- **`fresh`** before a thing of the state (`fresh typed: text = ""`) says it starts as the
  program says every time, and isn't kept. That's for what follows something outside the
  app: the time, a file that others change, a dialog that's open, a pointer being dragged.
  (`fresh` means that only there, before a name in a `state`; elsewhere it's a name.)
- What the clock does by itself (`every`) isn't kept at once: an app that counts seconds
  would be written to the drive for as long as it's open. It's kept with the next thing
  the person does, and at closing.
- An app tried out from where it's written (Bravo's Run) isn't kept: it starts as it's
  written each time. Nor is anything kept where there's no Theos storage.
- What a state can't say isn't kept by this: a game's world, a canvas's picture, what's in
  a file. An app that has those says in its state what it needs to make them again.
- Of Theos's own apps in Bravo, the Calculator comes back as it was (its sum, its tape,
  what's held). So does the Clock, another way: Theos rings its timer, so what it was
  doing is in the file Theos reads (`Clock.txt`), and its state is made from that each
  time (`fresh`). Notes, Contacts, the Calendar and the Game Studio each hold in one
  state what they read from their files, and are marked `fresh` until that's parted from
  what the person was doing; they start as they did before.

**The title** is a text like any other, so it can say something too:
`window "Shopping: {left(items)} to get"`. `size 320 by 200` is how big the window would
like to be, in dots (480 by 360 if it doesn't say).

In a window, Tab goes from one line to type on to the next, and Enter presses the first
button after the line being typed on. Esc closes an app that's being tried out in Bravo,
which ends it; in a window of its own, opened from the menu, Esc is a key like any other
(the app hears of it if it says what keys do) and the window's own button closes it. A
mistake in what a button does (an item that isn't there, a division by zero) stops the
app with its line and a sentence, as it would any program.

**More windows.** An app has its first window for as long as it's open, and may have up
to seven more. Each of those says `when` it's shown, by one of the state's truths:

```
state
    showing_help: truth = false
end

window "Notes" size 480 by 360
    button "Help" does
        showing_help = true
    end
end

window "Help" size 300 by 160 when showing_help
    label "Type your notes. They're kept as you go."
    button "Thanks" does
        showing_help = false
    end
end
```

It's the same rule as a dialog's: nothing is opened or closed by a word of its own. The
window is there while the truth is true; the person closing it with its own button makes
the truth false. It is a window of the desktop's like any other (moved, made bigger, put
behind another), all the app's windows are described together and look at the one state,
and each has its own lines to type on, menus and dialogs. Closing the first window closes
the app. `size` is 360 by 260 if it doesn't say. Theos keeps six windows for people's
programs in all, an app's other windows among them; one asked for when none is free is
closed again at once (the truth goes false), with a word to the person.

**The pointer held down.** After a canvas's drawing lines come, in this order and each only
if wanted, `pressed`, `dragged` and `released`. The app is told one thing at a time, in
the order they happened; if the pointer moves again before the app has heard of the last
move, only the newest place is told (so a slow app falls behind in detail, never in
time), but a press and a letting go are never dropped.

Not made yet: a field that goes into part of something (`into person.name`), a picture as
a thing in a window by itself (a canvas draws one with `picture`), and windows that
aren't the desktop's own kind (without a title bar, or always on top).

## Sub-languages: the words for one kind of work

Different work wants different words. A program that draws thinks in shapes and colours; one
that looks after a club's members thinks in records and questions about them. Bravo has a
sub-language for each kind of work, brought in by a line at the top of the program:

```
use graphics
```

They aren't languages apart, each to be learnt from the beginning. A program that draws and
one that works out an average are the same Bravo, checked by the same checker, tidied by the
same formatter, written in the same editor; what `use` adds is a vocabulary. Without the
line those words are the program's own to use as it likes, so a new sub-language can never
break a program written before it; with it, the checker won't let the program give them
another meaning. A program can use several.

| | For | Today |
|---|---|---|
| `graphics` | pictures, things that move, games | made: drawing, frames, the keys and the pointer |
| `data` | figures: adding up, the middle, the spread, counting | its first words made; tables of records, charts and files to come |
| `store` | keeping things from one run to the next | made: values kept under a name, and files of words, in a folder of the program's own |
| `time` | the date, the time of day, waiting | made |
| `sound` | tunes, and sounds for games; reading aloud; dictation | made: notes by name, tones, beeps, words read aloud, what's said typed |
| `game` | games in a flat world: things that fall, roll, stack and bounce, and what touches what | made, a first version: blocks and balls; pictures for them to come |
| `game3d` | the same in space | made, a first version |
| `machine` | the computer itself: bits, bytes taken apart and put together, files as bytes, what the computer has | made (a first version) |
| `maths` | more of numbers: logarithms, the hyperbolic functions, the error function, rounding that keeps a number a number, a number to so many decimals | made |
| `shade` | what a shader looks up in its pictures (a shader itself is a Bravo program: "Shaders", below) | made |
| `nets` | the sums small networks are made of, for a program that is one (Theos listens with one) | made |
| `memory` | the computer's own memory, for the parts of Theos everything else rests on | made: for those parts alone |

### graphics

A program that says `use graphics` has a **paper**: a picture, measured in dots from its top
left corner, x to the right and y down. Bravo's editor shows it under the program as it's
drawn. (The Terminal has nowhere to show a picture, and says so.)

```
use graphics

function main()
    paper(480, 300)
    var x = 240.0
    var y = 60.0
    var dx = 3.0
    var dy = 0.0
    while true
        -- The arrows push the ball, Space kicks it up.
        if key("left") then
            dx = dx - 0.3
        end
        if key("right") then
            dx = dx + 0.3
        end
        if key("space") then
            dy = -9
        end
        dy = dy + 0.4
        x = x + dx
        y = y + dy
        if x < 16 or x > 464 then
            dx = -dx
            x = max(16, min(x, 464))
        end
        if y > 284 then
            y = 284
            dy = -dy * 0.85
        end
        background(colour(24, 28, 44))
        ink(orange)
        circle(x, y, 16)
        ink(white)
        write("Arrows and Space", 10, 8)
        next_frame()
    end
end
```

| | |
|---|---|
| The paper | `paper(wide, tall)` a fresh white one (640 by 400 if the program never asks; 2,000 each way at the most); `paper_wide()`, `paper_tall()`; `background(colour)` paints it all |
| How things are drawn | `ink(colour)` the colour of what's drawn next; `pen(wide)` how thick lines are; `letters(tall)` how tall words are; `bold(true)` for heavy letters, `bold(false)` for plain ones again |
| Shapes | `dot(x, y)`, `line(x1, y1, x2, y2)`, `box(x, y, wide, tall)` and `outline(x, y, wide, tall)`, `round_box(x, y, wide, tall, corner)` a box with rounded corners, `circle(x, y, radius)` and `ring(x, y, radius)`, `triangle(x1, y1, x2, y2, x3, y3)`, `write(words, x, y)`; `written_wide(words)` is how wide the words would be written now, for putting them in the middle of something or at its right |
| An app's room | `room_wide()` and `room_tall()`: how big a canvas that fills the app's window is now (what a press on it is measured against) |
| Colours | `black white grey red orange yellow green blue purple pink brown`, and `colour(red, green, blue)` for any other (each from 0 to 255). A colour is a value of type `Colour`, to be named, kept in lists and handed to functions like any other |
| Pictures from files | `picture(file, x, y)` a picture at its own size, its top left corner there; `picture_sized(file, x, y, wide, tall)` the same made that big; `picture_wide(file)` and `picture_tall(file)` how big it is, in dots (0 when there's no such picture, so a program can ask before it draws). The file is one in the program's own folder (where `store` keeps things), or any picture in Theos storage by its name: a photo's will do. PNG and JPEG, and the other kinds Photos opens; see-through parts stay see-through. A program may have 64 pictures of 24 million dots between them; one bigger than 2,000 dots a side is made smaller as it's read |
| A picture filling a box | `picture_filling(file, x, y, wide, tall)`: the picture made to fill the box, its middle kept and what sticks out left off, whatever shape it is; it gives whether there was such a picture, and draws nothing where there wasn't (or the file isn't one). These are kept small (no bigger than 200 dots a side for a box that size, 720 for a bigger one, times the screen's scale; a camera's photo is read at an eighth of its size, a fraction of the work), up to 400 of them and ten million dots, the ones drawn least lately making room: so a program can show a list of photos as long as it likes, which `picture`'s 64 don't allow |
| Things that move | `next_frame()` shows the picture as it now is and waits for the next frame, a fiftieth of a second after the last; `seconds()` since the program started |
| Steering | `key(name)`: is that key down? (`"left"`, `"right"`, `"up"`, `"down"`, `"space"`, `"enter"`, a letter or a digit); `pointer_x()`, `pointer_y()` where the pointer is on the paper, `pointer_down()` whether its button is held |

While a program that draws is running, the keys are its own (so the arrows steer the ball
and don't walk through the program's text), and Esc stops it. Shapes have smooth edges.
Nothing a program asks for can hurt: a line to a million dots away is cut to the paper, and
drawing shares the time out as everything else a program does.

### data

```
use data

function main()
    let rain = [12.5, 0, 3.2, 8.8, 0, 0, 21.4]
    show "This week: {sum(rain)} mm, {mean(rain)} a day"
    show "The wettest day had {largest(rain)}, the middle one {median(rain)}"
    show tally(["dry", "wet", "dry", "dry"])
end
```

| | |
|---|---|
| A list of numbers (whole ones too) | `sum`, `mean`, `median`, `smallest`, `largest`, `spread` (how far they lie from their mean as a rule: the standard deviation), `sorted` (in order, as a new list), `running` (each added to all before it) |
| A list of texts | `tally`: how many there are of each, as a table |
| A text | `words_in`: its words, each a run of letters and figures in any alphabet, as a list (`words_in("Rock-a-bye, baby!")` is `["Rock", "a", "bye", "baby"]`); `alphabetic`: whether every letter of it is a letter of some alphabet (`alphabetic("Élan")` is true, `alphabetic("R2")` false) |

These are done by Bravo itself, so they answer the same in the editor, in the Terminal and
in `tools/bravotest`. Still to come for it: questions asked of lists of records (below),
charts drawn on the paper, tables read from files.

### store

What a program must still know tomorrow, it keeps:

```
use store

record Member
    name: text
    paid: truth = false
end

function main()
    var members: list of Member = kept("members") or else []
    add(change members, Member(name: ask("Who has joined?")))
    keep("members", members)
    show "{count(members)} members now."
end
```

| | |
|---|---|
| Values | `keep(name, value)` keeps a value of any type under a name; `kept(name)` gives it back, as a maybe; `forget(name)` |
| Files of words | `write_file(name, words)`, `read_file(name)` (a maybe: nothing if there's no such file), `file_names()` |
| Past the program's folder | To look, not to change: `files_of(kind)` the names of the files of a kind anywhere in Theos storage, the newest first (`"pictures"`, `"films"`, `"sounds"`, `"documents"`, `"pdfs"`; up to 2,000, a name that's in two folders once); `open_file(name)` a file opened in the app that opens such files, as a double click in Files does (whether there was such a file: the program's own folder is looked in first); `pdf_words(file)` the words on a PDF's pages (a maybe), as the PDF reader's own program in Bravo reads them: lines with tabs between their parts, `title` and the title, `page` and a number before each page's lines, an empty line at a gap, and for each line of words its letters' size, where it starts and ends across the page (tenths of a dot) and the words. Up to 80 pages of a file up to 96 MB |

`kept` gives a maybe because there may be nothing to give: nothing was ever kept under that
name, or what's there isn't a value of the type the program now says it is. The program
says the type where it uses `kept`, since it could be anything
(`let scores: list of whole = kept("scores") or else []`), and what comes back is always
either a whole, proper value of that type or nothing, never something half right. A record
that has gained a field since it was kept comes back with what the field starts as, if the
record says; one that has lost a field comes back without it.

What's kept is words anyone can read, written the way the value would be written in a
program, a list's or a table's items a line each:

```
[
    Member(name: "Ann", paid: true),
    Member(name: "Ben", paid: false),
]
```

Each program has a folder of its own for this, `Documents/Bravo/` and then the program's
name, in Theos storage, and that folder is all a program can reach: a name that would lead
anywhere else (one with `/`, `\` or `:` in it) stops the program where it stands. A name with
no ending of its own gets `.txt`, so what's kept as `"members"` is the file `members.txt`
there, which Files shows, the Text Editor opens, and a person can put right by hand. What a
program forgets goes to the Recycle bin, like anything deleted on Theos. One file can hold
4 MB of words and the folder 500 files.

### time

| | |
|---|---|
| The date | `year()`, `month()`, `day()`, and `weekday()`, its name (`"Monday"`) |
| The time of day | `hour()` (0 to 23), `minute()`, `second()`; `hours24()`: whether the person's clock counts the hours to 24 (Settings, Date & time), for showing times their way |
| Waiting | `wait(seconds)`: the program stands still that long (parts of a second too: `wait(0.5)`) |
| The sun and the moon | `sunrise()` and `sunset()`: in minutes after midnight, where the computer is (the town chosen in Settings, Date & time), as maybes: nothing when no town is chosen, or the sun doesn't rise or set today; `daylight()`: how many minutes it's up today (1440 all day, 0 not at all; nothing without a town); `moon()`: what the moon is (`"Waxing crescent"`), and `moon_lit()`: how much of it is lit, from 0 to 100 |
| Alarms | `sound_alarm(words)`: Theos rings, as it does for an alarm: a notice with the words and a chime until it's put away (or put off ten minutes), heard with the program's window hidden; `busy(true)`: an app is at work (a timer counting down), so closing its window only hides it, until `busy(false)` (or the program ends) |
| A day on the calendar | `holiday_on(year, month, day)`: the holiday or special day it is in the country of the town chosen in Settings, Date & time (the United States's when none is), `""` for none; `moon_change_on(year, month, day)`: 0 on the day of a new moon, 1 a first quarter, 2 a full moon, 3 a last quarter, -1 any other day; `sun_on(...)` and `moon_on(...)`: the sun and the moon that day in words, as the Calendar shows them (`""` when no town is chosen) |

`uptime()` is how many seconds Theos has been running, with their fractions: it goes on
while a program is closed and begins again when the computer is started, so a stopwatch
can be exact from one opening to the next (`apps/bravo/clock.bravo` keeps both that and
the time of day, and goes by the time of day where Theos was off between).

The clock is the one in the corner of the screen. (`seconds()`, in `graphics`, is how long
the program has been running.) Theos's own Clock is written with these words
(`apps/bravo/clock.bravo`), and its Calendar (`apps/bravo/calendar_app.bravo`).

### sound

```
use sound

function main()
    for each name in ["C4", "E4", "G4", "C5"]
        note(name, 0.25)
    end
    note("rest", 0.25)
    note("G4", 0.5)
end
```

| | |
|---|---|
| A tune | `note(name, seconds)`: a note by its name, played after the notes before it; `tone(hertz, seconds)`: the same by how many times a second it sounds |
| Sounds on top | `beep(hertz, seconds)`: heard at once, over the tune (a game's bumps and bleeps) |
| | `sounding()`: is anything still playing? `quiet()`: stop it all |
| Reading aloud | `say(words)`: the words read aloud in Theos's voice, as Read aloud reads a document (what's being read stops for them); `saying()`: is it still reading? `stop_saying()`: stop |
| Dictation | `can_dictate()`: can this computer take dictation (it has a listening file and a core to listen on)? `dictate()`: from now on what's said into the microphone is typed where the keys go, as a keyboard would type it; `dictating()`: is it on? `stop_dictating()`: stop |

A note's name is its letter (A to G), `#` or `b` after it for a sharp or a flat, and its
octave: `"C4"` is middle C, `"A4"` the A that sounds 440 times a second, `"F#3"`, `"Bb5"`;
`"rest"` is a silence as long. The program doesn't wait for its notes: it lines them up and
carries on, so a game can draw while its tune plays, and a program that wants to wait says
so (`while sounding() ... wait(0.1) ... end`). A tune still playing when the program reaches
its end is played out; Esc or Stop ends it. A note can last 30 seconds, and 256 can wait in
line (a program with more to play waits its turn).

A program's sounds are heard as a game's are on Theos: while its window is in front, and
not over music or a video that's playing. When they can't be heard the notes go by in
their own time all the same, so the program behaves no differently.

### game

A game's world, kept for the program: things in it fall, slide, roll, stack and bounce as
they would, and the program makes them, pushes them and asks what touches what. (It's the
mathematics core's solid bodies under these words; how the layers fit, and the game studio
they're for: [games.md](games.md).)

```
use graphics
use game

function main()
    paper(480, 300)
    let ground = block("ground", 240, 290, 480, 20)
    fixed(ground)
    let hero = ball("hero", 80, 200, 14)
    paint(hero, blue)
    while true
        if key("right") then
            push(hero, 12, 0)
        end
        if key("space") and on_ground(hero) then
            push(hero, 0, -260)
        end
        advance()
        background(white)
        draw()
        next_frame()
    end
end
```

A thing is a value of type `Thing`. It can be named, handed to functions, kept in lists
and records and compared with `is`; it isn't a number, and the checker says so.

| | |
|---|---|
| Making things | `block(kind, x, y, wide, tall)` and `ball(kind, x, y, radius)` give a `Thing`: its kind is a word of the game's own (`"coin"`), the place is its middle's; `take_away(thing)`; `there(thing)`: is it still in the world? |
| How it behaves | `fixed(thing)`: it never moves (the ground); `upright(thing)`: it never turns (a figure on its feet); `ghost(thing)`: other things pass through it, and what touches it is still told (a coin); `driven(thing)`: it goes as the program says and pushes what it meets (a lift) |
| How it looks | `paint(thing, colour)`, `caption(thing, words)`, `layer(thing, n)` (higher over lower), `hidden(thing, truth)` |
| Where it is | `x_of(thing)`, `y_of(thing)`, `angle_of(thing)` (degrees), `speed_x(thing)`, `speed_y(thing)` (dots a second); `put(thing, x, y)` and `turn(thing, degrees)` at once, pushing nothing |
| Moving it | `go(thing, x, y)`: the speed it goes at from now; `push(thing, x, y)`: speed added to what it has (a kick, a jump); `spin(thing, degrees)`: how fast it turns |
| What it's made of | `bouncy(thing, amount)` (0: not at all, 1: it keeps all its speed), `grip(thing, amount)` (0: ice, 1: rubber), `heavy(thing, times)` |
| The world | `gravity(x, y)` (dots a second, every second: 0, 600 to begin with; 0, 0 for a world seen from above); `advance()`: the world a fiftieth of a second later; `draw()`: the world onto the paper; `look_at(x, y)`: that place in the paper's middle; `follow(thing)` |
| What happened | `touching(thing, kind)`: the things of a kind it met in the last `advance`, as a list; `touches(thing, other)`; `on_ground(thing)`: is something solid under it?; `bump(thing)`: how fast its hardest meeting was (for a sound as loud as the bump) |
| Joining things | `hinge(thing, other, x, y)`: the two turn about that point of the world and stay together there (a wheel on its axle, a lid); `pin(thing, x, y)`: the thing turns about a point of the world itself (a door, a see-saw); `rod(thing, other)`: their middles stay as far apart as they are; `rope(thing, other, length)`: no further apart than that; `hang(thing, x, y)`: on a rope from that point of the world, as long as the thing is far from it; `let_go(thing)`: everything it's joined to, let go of. Rods and ropes are drawn; hinged things don't bump into each other |
| Finding things | `things(kind)`: every thing of a kind; `thing_at(x, y)`: the thing at a place (a maybe); `kind_of(thing)`; and what a thing looks like, read back: `colour_of(thing)`, `caption_of(thing)`, `wide_of(thing)`, `tall_of(thing)` |
| Scenes | `scene()`: the whole world as words; `load_scene(words)`: those words made the world again. With `store`, a level is a file: `write_file("level one.scene", scene())` |
| Pictures on things | `picture_for(thing, file)`: a picture shown on the thing in place of its plain shape, as wide and tall as the thing and turned with it (a file found as `graphics`' `picture` finds one; no name: its plain shape again); `picture_of(thing)` its name. A scene keeps it (`picture "hero.png"`) |
| For a tool that lays levels out | `everything()`: every thing there is; `resize(thing, wide, tall)` (a ball: as wide across); `rename(thing, kind)`; `freed(thing)`: no longer fixed or driven; `keep_upright(thing, on)` and `pass_through(thing, on)`: `upright` and `ghost` turned on or off; and what `fixed`, `bouncy` and the rest set, read back: `moves_of(thing)` ("free", "fixed" or "driven"), `shape_of(thing)` ("block" or "ball"), `is_upright(thing)`, `is_ghost(thing)`, `is_hidden(thing)`, `bouncy_of(thing)`, `grip_of(thing)`, `heavy_of(thing)`, `layer_of(thing)` |

Asking about a thing that's been taken away stops the program with a sentence (a thing's
number is never used again, so it can't be mistaken for another). A world holds 2,000
things and 4,000 joins. (Joins are in a flat world only, so far.)

### game3d

The same world with depth: x goes across, y away from the eye, z up. The words are the
flat world's with one more number wherever there's a place, a size or a speed, and an eye:

```
use graphics
use game3d

function main()
    let ground = block("ground", 0, 0, -10, 700, 700, 20)
    fixed(ground)
    let crate_one = block("crate", 120, 0, 21, 40, 40, 40)
    paint(crate_one, brown)
    let hero = ball("hero", -150, 0, 20, 20)
    eye(0, -520, 300)
    look_at(0, 0, 40)
    while true
        if key("right") then
            push(hero, 10, 0, 0)
        end
        advance()
        draw()
        next_frame()
    end
end
```

| | |
|---|---|
| Making things | `block(kind, x, y, z, wide, deep, tall)`, `ball(kind, x, y, z, radius)`; `take_away(thing)`, `there(thing)` |
| How it behaves and looks | `fixed(thing)`, `upright(thing)`, `ghost(thing)`, `driven(thing)`; `paint(thing, colour)`, `hidden(thing, truth)` |
| Where it is | `x_of(thing)`, `y_of(thing)`, `z_of(thing)`, `angle_of(thing)` (about the upward direction), `speed_x(thing)`, `speed_y(thing)`, `speed_z(thing)`; `put(thing, x, y, z)`, `turn(thing, degrees)` |
| Moving it | `go(thing, x, y, z)`, `push(thing, x, y, z)`, `spin(thing, degrees)` |
| What it's made of | `bouncy(thing, amount)`, `grip(thing, amount)`, `heavy(thing, times)` |
| The world | `gravity(x, y, z)` (0, 0, -600 to begin with); `advance()`; `draw()`: the world as the eye sees it, with a lamp and shadows, over the whole paper; `eye(x, y, z)`: where the eye is; `look_at(x, y, z)`: what it looks at; `follow(thing)`: it looks at the thing and keeps its distance |
| What happened, finding things | `touching(thing, kind)`, `touches(thing, other)`, `on_ground(thing)`, `bump(thing)`; `things(kind)`, `kind_of(thing)` |
| Scenes | `scene()`, `load_scene(words)` (a scene in space begins `space 1`) |

A program's world is flat or in space, not both. Not made in space yet: words on things,
and finding the thing under the pointer.

### machine

**`machine`** is for programs about the computer itself: a whole number's bits, bytes
taken apart and put together (for files of other makes), a file read and written as
bytes, and what the computer has to say for itself. A row of bytes is a `list of byte`
(19 December 2026): whole numbers from 0 to 255 kept a byte each, with places counted from
1 as in any list (and two rows are joined with `&`, as two lists are). Its items are whole
numbers as they're read; one put in that isn't from 0 to 255 stops the program, and one
written out in a list of bytes that isn't is said by the checker. A list of bytes goes
where a list of whole numbers is wanted (copied, as a whole number goes where a number is
wanted), and `bytes(list)` makes a list of whole numbers one; the words below that take
bytes take either. Where a list of whole numbers took sixteen bytes an item, a list of
bytes takes one, which is what files, pictures and the kernel's engines are made of.

```
use machine

-- How big a picture is, from the first bytes of its file (a BMP keeps "BM", then,
-- further on, how wide and how tall, each in four bytes with the lowest first).
function main()
    if have bytes = read_bytes("photo.bmp") then
        if count(bytes) >= 26 and text_at(bytes, 1, 2) is "BM" then
            show "{signed(bytes, 19, 4)} by {signed(bytes, 23, 4)}"
        end
    end
end
```

| | |
|---|---|
| Bits | `bits_and(a, b)`, `bits_or(a, b)`, `bits_xor(a, b)`, `bits_not(a)`: a whole number's 64 bits, bit by bit; `shift_left(a, places)` (bits pushed off the top are gone) and `shift_right(a, places)` (which keeps the sign, as halving does), from 0 to 63 places; `low_bits(a, count)`: its lowest so many bits and nothing else, which is how a sum is kept to what a byte, or 16 or 32 bits, can hold |
| Bits counted and found | what a processor has an instruction of its own for: `count_ones(a)`: how many of the 64 bits are 1; `first_one(a)`: the place of the lowest bit that's 1, counted from 0 (64 when none is), which finds the first free place in a map of bits; `last_one(a)`: the place of the highest (-1 when none is), which is how many bits a number needs, less one |
| 64 bits without a sign | as hardware and firmware count: `add64(a, b)`, `sub64(a, b)`, `mul64(a, b)` go round past the top rather than stop the program; `div64(a, b)` and `mod64(a, b)` divide as unsigned (by nought stops the program); `below64(a, b)`: whether a is below b, unsigned; `shift_down(a, places)` moves bits down with noughts coming in at the top (0 to 63 places); `unsigned_text(a)` writes it in figures, `hex_text(a, digits)` in hex capitals with at least so many digits |
| Bytes read as numbers | `unsigned(bytes, place, count)`: so many bytes (1 to 8) from a place as a whole number, the lowest first, as PCs keep them; `signed(...)` the same where the top bit means minus; `unsigned_big(...)` and `signed_big(...)` where the highest byte comes first (as networks and some files keep them); `float_at(bytes, place)` four bytes as a number, `double_at(bytes, place)` eight; `unsigned` and `unsigned_big` of one of a function's own names with `count` written out as 1, 2, 4 or 8 are one instruction of the processor's in machine code (since 26 December 2026), and `signed` and `signed_big` three at most (since 29 December), so a number is better read with them than a byte at a time; with how many bytes not written out so (a name, a sum, or 3, 5, 6 or 7) machine code has the word's own Rust called straight (since 30 December), a fifth of the time it took |
| Bytes read as words | `text_at(bytes, place, count)`: so many bytes as a text (UTF-8; what isn't shows as the mark for that) |
| Some of the bytes | `bytes_at(bytes, place, count)`: so many bytes from a place (none to all of them) as a list of bytes of its own |
| Numbers and words made bytes | `bytes_of(n, count)` a whole number as so many bytes, lowest first (it has to fit); `bytes_of_big(n, count)` highest first; `bytes_of_text(words)`; `float_bytes(n)` four bytes, `double_bytes(n)` eight; `single(n)`: the number as four bytes can keep it (the nearest of those there is), without the bytes between; a sum that machine code does itself, in two of the processor's instructions (since 27 December 2026: sums that must come out the bits a 32-bit sum gives are full of it) |
| Checksums | over so many bytes from a place, carried on from a running value (so a row can be summed in pieces): `crc32c_over(bytes, place, count, sum)`, the CRC-32C that Linux drives and iSCSI use, by the processor's own instruction where it has one (eight bytes at a time); `crc32_over(...)`, the CRC-32 of zip files, PNG pictures and partition tables; `crc16_over(...)`, the CRC-16 of older Linux drives. The running value goes in and comes out as it is: the usual CRC-32 of some bytes is `crc32_over` from 4294967295, with every bit of the answer turned over |
| What locks are made of | `sha256_of(bytes)`: the SHA-256 of some bytes, 32 bytes; `aes_locked(key, bytes)` and `aes_opened(key, bytes)`: every sixteen bytes locked, or opened, by AES with a key of 16, 24 or 32 bytes, each sixteen by itself (how one block bears on the next, which is what makes a way of locking, is the program's to write); `bytes_xor(a, b)`: two rows of as many bytes joined byte by byte, either but not both. Each is done by the processor's own instructions where it has them, so a drive locked by Windows is read at a drive's speed (`src/parts/bitlocker.bravo`) |
| Files as bytes | `read_bytes(file)`: a file's bytes (a maybe: nothing if there's none), from the program's own folder as `store` reads it, up to a million bytes; `write_bytes(file, bytes)` |
| The computer | `cores()`: how many processor cores it has; `memory()` and `memory_free()`: how many bytes of memory, and how many aren't in use; `battery()`: how full its battery is, from 0 to 100 (a maybe: nothing on a computer without one) |

A byte that isn't from 0 to 255, or bytes asked for past the end of the row, stop the
program with a sentence, as an item that isn't there does. What `machine` isn't, and won't
be for some time, is a way to reach hardware from a program: that needs a way for Theos to
hand one device to one program as it hands apps their files (the one exception, `firmware`
below, is the kernel's own, for one part). Of numbers of an exact size,
lists of bytes and of 16- and 32-bit numbers are made (`list of int16`, `list of int32`);
the rest (`uint32`, `float32`, `array 16 of byte`) are still only designed: until then
`low_bits` does their work. The words for bits are worked out as sums are, by
instructions and machine code (since 18 December 2026): an engine's loops are full of them.
The words for bits counted and found are one to four of the processor's instructions each
(since 22 December 2026); on a PC whose processor has none for counting bits (before about
2008) the interpreter's own code counts them. A checksum's running value is a whole number
from 0 to 4294967295 (65535 for `crc16_over`): anything else stops the program. So do a key
that isn't 16, 24 or 32 bytes, bytes for AES that aren't a whole number of sixteens, and two
rows for `bytes_xor` that aren't as long as each other.

### firmware

**`firmware`** is the machine's firmware's own code (ACPI's AML) reaching into the machine,
for the one program that runs that code: the kernel's part `parts/acpi.bravo`. Only the
kernel answers it, and only for that part; anything else asking is told what's running it
has no firmware to reach.

| | |
|---|---|
| Memory, ports and PCI | `read_memory(address, bytes)`, `write_memory(address, bytes, value)`; `read_port(port, bytes)`, `write_port(port, bytes, value)`; `read_pci(segment, bus, device, function, offset, bytes)` and `write_pci(..., value)` (1 to 8 bytes, lowest first) |
| Other address spaces | `read_region(space, address, bytes)` (a maybe: nothing if it can't be read) and `write_region(space, address, bytes, value)` (whether it could be): the embedded controller's (3) once Theos reaches it; `region_problem()`: what went wrong the last time |
| Time | `nanoseconds()` from any fixed time; `stall(microseconds)` and `sleep(milliseconds)` |
| Telling | `notify(device, value)`: the firmware's code says something happened to a device (the lid, a button); `tell(words)`: its warnings and debug output, for the log |
| Tables | `table_at(address, length)`: one of the firmware's tables kept in memory (a maybe); `find_table(signature, oem, oem_table)`: one by its names |

### drive

**`drive`** is for the kernel's parts that are a whole file system or read a partition table
(`parts/iso.bravo`, `udf.bravo`, `mac.bravo`, `ntfs.bravo`, `linux.bravo`,
`fatdrive.bravo`, `exfat.bravo`, `partitions.bravo`). The kernel answers its words for the
one volume the part was asked about, and only while it's being asked. Anything else that
asks is told what's running it has no drive.

| Word | What it does |
|---|---|
| `read_drive(place, bytes)` | so many bytes of the volume from a place on, counted from 0 (a maybe: nothing if they can't be read) |
| `read_stretches(places)` | several stretches of the volume as one row of bytes: two numbers for each, a place (-1: noughts) and how many bytes (a maybe). A folder scattered over a drive read in one go, with nothing copied to join it |
| `write_drive(place, bytes)` | those bytes put there: whether they could be. Refused unless the part was asked to add or change something, and past the volume's end always |
| `write_data(place, from, bytes)` | so many bytes of the file that's being added, from its byte `from` on (counted from 0), put at a place, with noughts past its end: whether they could be. The part never holds them, so a big file is written at the drive's speed |
| `flush_drive()` | the drive told to finish everything it was given: whether it did |

### maths

```
use maths

function main()
    show ln(exp(2.0))
    show decimals(2.0 / 3.0, 4)
    show rounded_down(1e20 + 0.5)
end
```

| | |
|---|---|
| Logarithms and their opposite | `exp(n)`: e to the power `n`; `ln(n)`: the natural logarithm; `log10(n)`: the logarithm to base 10 |
| Angles and the hyperbolic functions | `atan(n)` (the angle whose tangent it is, in radians; every program has `atan2`); `sinh(n)`, `cosh(n)`, `tanh(n)` and `asinh(n)`, `acosh(n)`, `atanh(n)` |
| The error function | `erf(n)` and `erfc(n)` (1 less it), which the normal distribution is made of; `log_gamma(n)`: the natural logarithm of the gamma function (which is the factorial one along: `exp(log_gamma(5.0))` is 24), which the others are made of |
| Rounding, a number kept a number | `rounded(n)` (halves away from nought), `rounded_down(n)`, `rounded_up(n)`, `truncated(n)` (towards nought): unlike `round`, `floor` and `ceiling`, which give a whole number and stop the program past what 64 bits hold, these give a number of any size |
| Is it a number? | `finite(n)`: false for infinity, and for "not a number" (what ln of a number below nought gives) |
| Dividing, come what may | `divided(a, b)`: `a / b`, except that by nought it gives infinity (or "not a number", for nought by nought) where `/` stops the program: for sums that test what they got (a spreadsheet's formulas show #NUM! for it) |
| In numbers of 32 bits | `sin32(n)`, `cos32(n)` (of an angle in radians), `ln32(n)`, `log10_32(n)`, `power32(a, b)` (`a` to the power `b`) and `atan2_32(a, b)`: worked out in numbers of 32 bits, what's handed over rounded to them first, for work that has to give the very bits a 32-bit sum gives (a PDF's colour functions, `src/pdf/func.bravo`) |
| Written to so many places | `decimals(n, places)`: the number with that many figures after the point (0 to 40), its exact value rounded half to even (`decimals(0.125, 2)` is `"0.12"`, `decimals(2.5, 0)` is `"2"`) |

They're worked out by Theos's own maths, as `sqrt` and `sin` are: the same bits on every
computer. A spreadsheet's formulas are written with them (`src/doc/formulas.bravo`). Each
of them but `finite` and `decimals` is a sum that machine code calls Theos's own function
for straight, with the numbers as they are (since 27 December 2026; before, a word was
found by its name each time, half a millionth of a second), and `finite` is a sum machine
code does itself, in three of the processor's instructions. So are `abs` of a number and a
number with a minus sign before it, in one each (since 28 December 2026).

### nets

A small network is sums, a great many of them: numbers multiplied by weights and added up,
layer after layer. `nets` is those sums for a program that *is* a network. Theos's own
listening is two (`src/parts/listen.bravo` and `listen_writer.bravo`, of two kinds): which
sums, in what order, on which of a file's numbers is the program's to say, in Bravo; the
sums themselves are done by Theos's maths core, four numbers at a time and on every core,
because Bravo's own machine code works a number at a time (the processor's wide registers
are planned for it: STATUS.md, under Speed).

The numbers are kept in **sheets**: so many rows, all as long as each other, a row after a
row, in a `list of byte` with four bytes to a number (as `float_bytes` writes one). A
network's channels are a sheet's rows and its moments in time the columns. A sheet stays
where it is from one word to the next: nothing is taken apart into Bravo's numbers on the
way. Rows are counted from 0 here, as a network's own tables count them.

| | |
|---|---|
| Sheets | `sheet_of(numbers)`: a list of numbers as a sheet of one row; `numbers_of(sheet)`: a sheet's numbers; `wider(halves)`: numbers stored two bytes each (as a network's file keeps them) made four bytes each |
| A sound's start | `spectra(sound, window, hop, lean)`: a sound (samples of two bytes) looked at every `hop` samples through `window` (as many samples as it has numbers, a power of two) for how much of each pitch is in it: a sheet with a row for each pitch, the lowest first. `lean`: how much of the sample before is taken off each first |
| The two big sums | `across(sheet, rows, weights, rows_out, bias, stride)`: every column through a table of weights (`rows_out` rows of `rows`), a bias added to each row that comes out (an empty one: none), every `stride`th column kept; `along(sheet, rows, taps, each, stride)`: every row with `each` taps of its own along it |
| Between them | `ramped(sheet)`: nothing below nought; `summed(sheet, other)`: two sheets added; `logged(sheet, guard)`: each number's natural logarithm, `guard` added first; `squashed(sheet)`: each number to between nought and one |
| Row by row | `levelled(sheet, rows)`: each row brought to a mean of nought and a spread of one; `row_means(sheet, rows)`: each row's mean, as a sheet one column wide; `row_scaled(sheet, rows, by)`: each row times a number of its own |
| At the end | `highest_rows(sheet, rows)`: for each column, which row has the biggest number in it |
| A sound taken whole | `sound_row(sound)`: a sound's samples (two bytes each) as a sheet of one row, from -1 to 1; `unfolded(sheet, rows, taps, stride)`: stretches of every row laid side by side (for every `stride`th place, the `taps` numbers of each row from there on, a row for each row and tap): a table `across` them is a convolution of any shape |
| Curves | `bent(sheet)`: each number's hyperbolic tangent, between -1 and 1; `eased(sheet)`: each number times how much of a bell curve lies below it (a network's makers call it GELU); `swished(sheet)`: each number times itself squashed (SiLU); `multiplied(sheet, other)`: two sheets multiplied, number by number |
| Brought level | `evened(sheet)`: the whole sheet brought to a mean of nought and a spread of one; `column_levelled(sheet, rows)`: each column so, by itself; `row_shifted(sheet, rows, by)`: each row plus a number of its own |
| Attention | `turned(sheet, rows, per_head, rotary, theta, first)`: where each column stands turned into its numbers: the rows are groups ("heads") of `per_head`, the first `rotary` rows of each go in pairs, and each pair of a column is turned through an angle that grows with the column's place (counted from `first`) and falls from pair to pair towards a `theta`th of it; `attended(asking, keys, answers, rows, heads)`: every column of `asking` answered with a mix of `answers`' columns, by how well it matches each of `keys`' (the `heads` groups of rows each by themselves; `keys` and `answers` as long as each other); `with_column(sheet, rows, column)`: a sheet with one more column at its end (from an empty sheet, the column alone) |

Whatever doesn't fit (rows that don't divide a sheet, weights of another size) gives an
empty sheet rather than a stop (a word that changes every number gives the sheet back as
it was): the program sees it has none and says so in its own words. The sums are held to
the same sums done a number at a time (`bravotest listen`: 1,758 of them on sheets made up
at random).

### memory

**`memory`** (2 January 2027) is for the parts of Theos that stand alone ("Parts that stand
alone", below), the first of them what hands out the kernel's memory
(`src/parts/heap.bravo`).

| Word | What it does |
|---|---|
| `word_at(address)` | the eight bytes at an address, as a whole number |
| `put_word(address, value)` | a whole number put there |

In such a part each is one instruction of the processor's, and nothing looks after it: a
wrong address is a wrong address. That's why only Theos's own build makes a program that way,
and no program a person writes or opens ever is one. Anywhere else the two words are asked of
whoever runs the program, as every sub-language's are, and nobody in Theos answers them.

### shade, and shaders

A **shader** is what a picture in three dimensions is coloured by, asked for every corner
of every triangle and for every dot between them. In Theos a shader is a Bravo program
with two functions (decided 23 December 2026, with the rest of "the part every maker's
graphics driver needs", docs/graphics.md):

```
use "space"

record Given                    -- what it's set for one drawing
    to_screen: Map
    tint: Point
end

record Corner                   -- what a corner of the mesh brings
    place: Point
    facing: Point
end

record Carried                  -- what's carried from the corners to each dot between
    facing: Point
end

record Placed
    at: Screen
    carried: Carried
end

function corner(c: Corner, given: Given) returns Placed
    return Placed(at: placed(given.to_screen, c.place), carried: Carried(facing: c.facing))
end

function colour(carried: Carried, front: truth, given: Given) returns Dot
    let lit = 0.3 + 0.7 * max(unit(carried.facing).y, 0.0)
    return Dot(red: given.tint.x * lit, green: given.tint.y * lit, blue: given.tint.z * lit, solid: 1.0)
end
```

- **`corner`** is handed what a corner brings, a record of numbers (a mesh has a place, the
  way it faces and a spot on a picture: eight numbers, of which the record takes as many
  as it names, in that order), and gives back a record of two things: the corner's place
  on the screen (four numbers, before the divide that makes far things small) and a record
  of what's carried.
- **`colour`** is handed that record, with each number as it comes out between the corners
  for the dot, and gives back the dot's red, green, blue and how solid it is (a record of
  four numbers), or `nothing` for a dot that isn't drawn (it then `returns maybe` one).
- Either may take **`given`**, a record of numbers set for the drawing (the same record for
  both), and `colour` may take **`front`**, the truth of whether the triangle faces the
  eye. They're told apart by those names.
- **`use "space"`** is Theos's own file of places, directions and maps between spaces,
  written in Bravo, which any program can use: the records `Point`, `Spot`, `Screen`,
  `Dot` and `Map` (sixteen numbers, a column at a time), and `plus`, `less`, `scaled`,
  `along` (the dot product), `crossed` (the cross product), `length`, `unit`, `mapped`,
  `placed`, `moved`, `turned`, `mixed`, `between` and `picture_at`. Its sums are in the
  order Theos's Rust does them, a number at a time.
- **`use shade`** has what a shader looks up in the pictures it's handed:
  `red_at(picture, across, down)`, `green_at(picture, across, down)`,
  `blue_at(picture, across, down)` and `solid_at(picture, across, down)`: what its
  `picture`-th picture (from 1, a whole number written in the shader) has at a spot, each
  from 0 to 1.

**What a shader is made into** (`src/bravo/shade.rs`; `bravo::shader`). The program is
checked like any other, and can be run, stepped through and tidied like any other. Then
`corner` and `colour` are each made into a straight row of sums on numbers: every function
written into its caller, every record taken apart into its numbers, every loop written out
round by round, every `if` both ways worked out and one chosen. That row, as 32-bit words,
is the one form every maker's graphics chip can be made code for, and the form the
processor works out (`src/g3d/shade.rs`, which says what each word means): what's the
same for a whole drawing once, the rest for a run of dots at a time.

So a shader has only what can be treated so, and is told in plain words what can't:
lists, texts and tables; `while`, `leave` and `skip`; `show`, `fail` and `try`; `when`; a
loop whose rounds aren't known when the shader is made, or that come to more than 4,096;
a whole number that depends on what's worked out for a dot (`2.0`, not `2`, for a
number); `round`, `floor` and `ceiling` (`rounded_down` and `rounded_up`, of `maths`, keep
a number a number); a function that calls itself or `change`s what it's handed.

**Two things are a shader's own.** Its numbers are 32 bits long, as a chip's are, where a
program's are 64: each sum is one IEEE 754 operation, rounded to nearest, never joined
with another, and where IEEE 754 leaves a choice the shader's words don't (`max` is its
first number unless the second is larger or the first isn't a number, `min` likewise; an
answer that isn't a number is one plain "not a number"). So the processor gives the same
bits on every computer, with one exception that's Theos's own doing: on a PC its kernel
has the processor take numbers too small to be normal (below about 1e-38) as nought, for
speed in its own work, where apps there, and everything on ARM, keep them; so a shader's
number that small is nought in the one place and itself in the others. No dot's colour
can show it. And a number divided by nought is
infinity, as chips have it, where a program stops.

**The processor's own code** (since 23 December 2026). The row of
sums is made into machine code that works out four dots at a time, and the 3D core runs
that. The code makers are Bravo programs too (`src/g3d/makers/arm64.bravo` and
`x64.bravo`): each is handed the instructions and gives back the code as a list of
bytes, every one of the processor's instructions put together with `machine`'s words for
bits or written out byte by byte. A shader with a power, a sine, a cosine or a tangent in
it has no such code made and is worked out the plain way; so is one that holds more than
19 numbers at once on ARM (22 on a PC), or that rounds down or up on a PC.

**Held to the Rust.** The 3D core's lit shader is written this way
(`src/g3d/shaders/lit.bravo`, with `space.bravo` beside it), and `tools/g3dtest shade`
draws three solids with it and with the Rust one it stands for: the same picture, every
bit of every dot. What it costs is in docs/development.md, "Shaders written in Bravo".

## Safe by design, and fast for the same reason

**Every variable holds its own value.** There are no pointers and no references kept inside
data. Giving a list another name gives that name its own list:

```
var mine = [1, 2, 3]
var yours = mine
yours[1] = 100          -- mine is still [1, 2, 3]
```

(Theos shares the memory behind the scenes until one of them changes, so handing a long list
to a function costs nothing.) Things refer to each other by a number or a key (the third
item, the contact called "Ann"), as rows in a table do.

What follows from that one rule:

- no use of freed memory, no two parts of a program changing the same thing behind each
  other's backs, no data races: none of it can be written down;
- no garbage collector and no pauses: memory is given back the moment its owner goes;
- a compiler knows exactly where every value is and that nothing else touches it, which is
  what C compilers have to guess and Rust makes its programmers prove. This is the part
  that lets Bravo be compiled as well as they are.

Two things handed over in one call to be changed can't be the same thing, or one inside the
other. Fields are told apart before the program runs (`swap(change p.x, change p.y)` is
fine, `f(change p, change p.x)` is turned down); item numbers when it does
(`swap(change a[i], change a[j])` stops the program if `i` is `j`).

A value handed over to be looked at is held by that call until it's done. When the same line
also hands it to another call to be changed, as in `f(st, try g(change st))` (a call's values
are worked out in order, so `f`'s is taken before `g` runs), what `g` changes is copied first,
whole, so that `f` sees it as it was. Nothing goes wrong, but a big value copied at every
round of a loop is slow: put the changing call on a line of its own first (`let n = try
g(change st)`, then `f(st, n)`). In the ACPI interpreter (21 December 2026) six such lines
were most of a loop's time.

**Nothing is ever "null".** Something that might not be there is a `maybe`, and the checker
won't let it be used until it has been looked at (`if have`) or given a fallback (`or else`).

**The checker speaks plainly.** Every problem is a line number and a sentence:

```
line 5: `total` was made with `let` and stays as it is (make it with `var` to change it)
line 9: this `when` doesn't deal with `dot` (add it, or an `else`)
line 12: `+` can't work on `maybe whole` and `whole`: what might be nothing is looked at
         first with `if have`, or given a fallback with `or else`
line 14: `load` can fail: write `try load(...)` (with `else ...` to give a fallback)
```

**Mistakes while running stop the program at a known place**, with a sentence: an item that
isn't there (`item 4 was asked for, but the list has items 1 to 3`), a whole number past what
64 bits hold, a division by zero, the square root of a number below zero, a failure nobody
answered. Never a wrong answer or damaged memory. The same goes for a program that calls
itself for ever, one that takes memory until there's none, and one that never ends: Theos
stops each with a line and a sentence. `tools/bravotest` checks all of these, and that
30,000 test programs damaged at random are each either turned down or run to an end or a
stop of this kind.

**A program can only do what it's handed.** Today that's `show`: a program runs inside
Bravo's editor or the Terminal (themselves apps apart from Theos and from each other), and
can reach nothing there but what it shows. Files will come as a folder of its own and any
other file only when the person picks it. There's no internet in Theos to reach.

**Left out on purpose:** pointers, null, inheritance, hidden exceptions, macros, changing
what `+` means, variables shared between functions or threads.

## One way to write each thing

Every program has one standard form, and the formatter puts any program into it: four spaces
a level, one space round signs, a blank line between functions, comments kept where they
were. A line wider than a hundred letters is spread out at its brackets, one thing to a
line. Putting a program into the standard form never changes what it does (the tests run
every program both ways), and doing it twice changes nothing more.

That's also what will make blocks and text the same thing: a visual builder can turn its
blocks into this form and back and lose nothing.

## Designed, not built yet

**More for apps:** Theos's 3D stage in a canvas, and charts. An app closing itself. (A
canvas at the screen's own scale where things are set to Large or Extra large was on this
list until 16 December 2026: a program still counts in dots, and its paper's picture is
made with the screen's pixels, so its shapes, letters and pictures are as sharp as the
rest of the screen. A world in space is the exception: drawn a pixel a dot, and enlarged
smoothly.)

**More types, for files, pictures and speed:** `byte`, `int16`, `int32`, `uint32`,
`float32`, and `array 16 of T` (a fixed size).

**Loops that run on every core** (safe because values aren't shared), and a place for files
that many programs share (today a program's other files are beside it).

**Drag and drop.** The visual builder won't be a second language. It will be another way of
looking at the same file, and the design is what makes that possible: a screen is a
description (rows, columns, buttons), so it can be laid out by dragging; every statement is a
block with a clear beginning and `end`, every expression a slot; every slot has a type known
without running the program, so only pieces that fit can be dropped in; and there's one
standard written form.

## How it's built

`src/bravo` uses nothing of the kernel (only `alloc` and Theos's own maths, `real`), so it builds for Theos,
for its apps, and for the test tool. A program's text goes through:

| File | What it does |
|---|---|
| `lex.rs`, `parse.rs` | read the text into a tree that still has everything the writer wrote (`ast.rs`: comments, blank lines, numbers as they were spelt) |
| `fmt.rs` | writes that tree out in the standard form |
| `check.rs` | makes sure it means something, and turns it into `code.rs`: the same program with every name looked up and every operation settled by its types |
| `lower.rs` | turns that into instructions: each function a list of simple steps (go to, call, add, compare...), with only the values that are merely worked out left as trees |
| `run.rs` | carries the instructions out: a loop, a stack of frames for each task (`Stack`: the room past the last frame kept holding nothing, so machine code's frames cost what's put in them), and the tasks taking turns |
| `maker.rs` | makes machine code from the instructions that a processor can do directly: follows what kind of value each place of a frame holds at each instruction, and writes the code through one of two small assemblers, `arm64.rs` (a Raspberry Pi's processor) and `x64.rs` (a PC's) |
| `native.rs` | what that machine code needs as it runs: what it's handed beside its frame, the things it asks of Rust (`help`), and how values are laid out in memory, as this build of Theos has them (`Layout`) |
| `alone.rs` | a part of Theos that stands alone made ready: what whoever goes into it has to know, or what in it isn't machine code's to do by itself ("Parts that stand alone", below) |
| `pure.rs` | finds which functions only work values out, and which questions can be shared out over the cores |
| `image.rs` | a program made ready (instructions, what they name, machine code with the places of its parts) as bytes and back, so it can be kept and run again without being made again; its machine code put anywhere |
| `cores.rs` | shares such work out: a machine without a host on each core, a round's worth of work at a time |
| `share.rs` | the count every list, table, record and text has of how many hold it: a plain number until its value is shown to another core, kept the way that's safe for several cores from then on |
| `kit.rs` | the sub-languages: each one's words, what each takes and gives (all the checker needs), and the doing of those anybody can do (`data`); the rest whoever runs the program does (`Host::kit`: in Theos, `apps/docs/src/bravorun.rs`, with `paper.rs` for the drawing) |
| `play.rs` | the `game` and `game3d` words handed to the game layer (`src/game`: a world of things on the mathematics core's solid bodies, flat and in space, and scenes as words), which whoever runs the program keeps; only `draw` is the host's own |
| `keep.rs` | a value written as words and read back as a value of a type (`store`'s `keep` and `kept`), so whoever runs the program only ever handles a file's name and words |
| `compile.rs` | reading, formatting and `compile`; `compile_with` for a program in several files: whoever runs it gives each used file's text, a line's number says which file it's in (its high bits), and what's handed out (`Problem`, `Stopped`) has the file's name apart again |
| `step.rs` | going through a program a line at a time: which lines it can stop at, and (`Stepper`) whether it stops at the one it has come to, given what was asked for last (the next line, into a call, out of this function, on) and the lines marked |
| `ui.rs` | what an app's window holds (columns, rows, labels, buttons, fields, ticks) and what a person can do to it; the interpreter makes the first from the window's description and takes the second from whoever runs the program (`Host::window`) |

Theos's kernel carries only what runs a program (`code`, `run`, `native`, `share`, `cores`,
`kit`, `keep`, `image`, `play`, `ui`, `step`, and `lex` for the words in what's kept): since
1 January 2027 what makes one ready there is the compiler written in Bravo
(`../src/parts/compiler*.bravo`, 8,000 lines and the same byte for byte), made into machine
code by this one as Theos is built. The apps that make the person's own programs ready (Bravo,
the Terminal, Documents' formulas) still carry the files above.

In Theos, `apps/docs/src/bravoedit.rs` is the editor (the Text Editor's own editing, with a
program's colours, the checker's marks, Run, Step, Check and Tidy round it; `bravoseen.rs`
shows what's to be seen of a program stopped at a line), `terminal.rs` the
Terminal, and `bravorun.rs` what both run a program with: the interpreter on a stack of its
own (`apps/sdk/src/side.rs`), given a turn of a hundredth of a second each frame, so the
window stays awake and Stop works however long a program goes on. A program that asks
something, waits, or has a full line of notes is paused the same way until there's an
answer, the time has come, or a note has finished. `stage.rs` is what a running program
looks like in a place on the screen (its words, its picture, the line an answer is typed
on, an app's window laid out and drawn), which the editor shows under the program's text
and `player.rs` shows as a whole window: the window a program opens in from the
Applications menu. `bravoguide.rs` shows [bravo-guide.md](bravo-guide.md), which is built
into the program, in the editor's pane.

**Instructions, not a tree.** Until 15 December 2026 the interpreter walked the checked
program as a tree, with a call of its own for every block inside a block and every call
inside a call. Where a running program had got to was then spread up the interpreter's own
stack, which is why a function could only call itself a few hundred deep, and why a
program couldn't be put down part way and picked up again. Now `lower.rs` turns each
function into a list of instructions (`code.rs`: `Ins`), and `run.rs` is a loop that takes
them one at a time. A function that's running is a *frame*: a row of places in a stack
(its own names first, then the places the instructions work in) and the number of the
instruction it's at. That gives three things:

- a **task** is nothing more than a stack of frames of its own, so `together` is the
  loop going from one task's frames to another's at the words that wait;
- a program can call as deep as its memory allows (ten thousand calls inside each other
  before it's taken to be a function calling itself for ever), using none of the
  interpreter's own stack for it;
- the instructions are what machine code is to be made from: the compiler's first half.

What's still a tree is a value that's only worked out (`a.x * 2 + count(list)`), without
calling the program's own functions or waiting: `Ins::Eval` hands it to the tree-follower
there always was. A call inside such a value is taken out first into a place of the frame,
in the order the program's reader would expect, so the tree left over has none. Sums and
comparisons of whole numbers and numbers, a record's field, a list's item, and all of what
decides which step is next have instructions of their own. `tools/bravotest ins FILE`
prints a program's.

**Machine code.** When a program is about to run on Theos, machine code is made for the
parts of it a processor can do in an instruction or two of its own (`maker.rs`): sums
and comparisons of whole numbers, numbers and truths; which instruction is next; loops
that count (`repeat`, `for ... from ... to`, `while`), and `for each` over a list of such
values; reading and writing such values as a list's items and a record's fields. Those
are where an interpreter loses most, because it spends dozens of the processor's
instructions finding out what to do for each one it does.

**Calls** (15 December 2026, late). A function that calls another of the program's functions
goes straight into the other's machine code, and comes straight back with the answer. The
called function's frame is made in the stack's spare room, straight after the caller's:
what it's handed is moved in (sixteen bytes each, whatever it is), and a note of the call
(`native::Called`: where to come back to, the caller's frame, which function, where the
answer goes) is written in a row of notes the interpreter lent. Its other places hold
nothing already (since 22 December 2026): the room past the last frame is kept so, by the
interpreter and by every function that gives back in machine code, which leaves its frame
holding nothing again and looks, to do it, only at the places some way through the
function may have put something in (worked out for every instruction as the machine code
is made). So a frame costs what's put in it, not what it has room for: a function of two
hundred names that gives back on its fifth line pays for five. The interpreter knows nothing of such a call while it lasts.
If machine code has to go back to the interpreter inside one (an instruction it has no
code for, something that can't simply be done), the interpreter reads the
notes and makes each noted call a frame of its own, exactly as if it had made the calls
itself, and carries on from the innermost. A function gives back in machine code only
from a call machine code made, and only when its frame can be left as it stands; from a
frame the interpreter knows of, the interpreter gives back. There's a limit on the notes
(256 calls inside each other) and on the spare room; past either, machine code goes back
at the call, the interpreter makes that one, and machine code carries on inside it. How
deep a program may call, and what it's told when it goes too deep, is still the
interpreter's to count and say.

**Texts, lists, tables and records in machine code.** These are counted (how many hold
each), so machine code left them alone at first. It now knows, by a name's type, when a
place holds one of them or nothing (`Kind::Counted`), and does three things with them.
Moving one (handing it to a function, giving it back, out of a working place) is copying
sixteen bytes and marking the old place empty: nobody holds it more or less than before.
One more holder (a list's item or a record's field read, a name copied) is one added to
its count, in the careful way where other cores may be counting too ("Values and cores"
below). One fewer (a function done, a place written over) is one taken off; the last holder
letting go, when the thing itself is given back to memory, and one of several cores' holders
doing so are Rust's to do, which machine code calls for that and goes on. So a function
handed a list is called and comes back without the interpreter.

**Gone on with, not gone back from** (1 January 2027). Going back to the interpreter costs
more than the instruction it's for: everything around it, up to the next way in, is the
interpreter's too, and so is giving back from every call it's inside. So where machine code
used to hand over and could have asked, it asks Rust and goes on. The rounds it may do before
whoever runs the program is asked whether to carry on (`Ctx::left`) used to send it back when
they were done: it has the question asked from where it is, with every register kept, and
gets as many again (`HELP_ROUND`, `run::more_rounds`); so with the memory a program may make
before it's asked about (`native::may`). Where the answer is no, or a core's task has done its
share, it does go back, and the interpreter stops the program, or puts it down, where it
stands. A record or a list that somebody else holds too, about to be changed, is made the
program's own, and the instruction done again from its beginning (`HELP_OWN`). Something whose
kind isn't known from the program's types is looked at, and gone by if it's what it has to be.
The compiler in Bravo compiling every Bravo file there is went back a million times before
this, and now six hundred.

**What machine code makes and lets go of itself** (2 January 2027). A record, a case that holds
things or a list whose parts are values already worked out (written out, out of a place, the
program's own), a text written out, and an empty list are made by the program's own machine code,
in the place they're wanted (`maker.rs`: `made_here`, `make_value`), and the last holder of a
record, a case or a list lets go of it there too. Nobody is asked for the memory: a program has a
stock of it (`native::Stock`), a pile of blocks for each size from 16 bytes to 512 in sixteens,
each block's first word saying where the next is. What's let go of goes onto its pile, and the
next of that size is taken off it, a dozen instructions either way. Rust is asked only when a
pile is empty (it gives one, then two, then four, up to 64 at once), when so much has been made
that whoever runs the program is to be asked whether it may have more, and for what's bigger than
512 bytes. Every block is one of Rust's allocator's, of exactly the size it was asked for, so it
makes no difference which of the two made a value and which lets go of it. A program that has let
go of a great deal doesn't keep it from others: the stock is given back when the program is done,
and each time it has made 16 MB more.

Letting go goes no deeper however deep the value does. What a record holds is let go of from its
last thing to its first; where it was the last holder of another record or list, that one is gone
through first, and the record waits: its count, which nobody needs now, says who waits for it, and
the top half of how many things it has says how many are left. So a row of a hundred thousand,
each holding the next, takes no memory to let go of. A list of values that's full is moved to
twice the room the same way, and a list emptied where it is (`name = []`) lets go of what's in it
and keeps its room. Texts, tables and lists of bytes still have Rust's memory behind them, and are
Rust's to make and let go of when nobody else holds them; one holder more or fewer is machine
code's, and so it is for a place whose kind the types don't say.

**Parts that stand alone** (2 January 2027). Everything above still leans on something: on
memory handed out by the kernel, on Rust for a list made or a text compared, on the
interpreter when something is out of the ordinary. What memory itself is handed out by can
lean on none of them. A part that stands alone is a Bravo program of whole numbers, truths,
its own functions and `memory`'s two words, made into machine code that asks nobody anything:

- **What it may be made of.** Both checkers turn down a value of any other kind, where it
  stands (`compile_alone`; `built` with `alone` in the compiler in Bravo). Both makers then
  say at which line there's an instruction that isn't machine code's to do by itself: a word of
  another sub-language, a value asked of Rust, a `try`. Bits counted too (`count_ones`): a PC's
  processor from before about 2008 hasn't the instruction, and nobody's there to do it instead.
- **Going into it.** `bravoc --alone` writes, beside the machine code, what whoever goes into
  it has to know (`src/bravo/alone.rs`): where each function begins, which place its answer is
  in at each `return`, and how many places and calls the functions take inside one another at
  the most. So its room is set aside beforehand, and a function that comes back to itself is
  turned down. `src/alone.rs` writes what a function is handed into its first places, goes to
  where it begins, and reads the answer's place. Whoever asks holds a lock meanwhile.
- **What can still go wrong.** A sum past what a whole number holds, or a division by nought,
  ends a program with a sentence. Here it ends the kernel, which says so: it was holding what
  everything else rests on.

The same compiler makes them: the instructions, the registers and the assemblers are those of
every other program, and a part that stands alone can be run as instructions, over a memory
that's only pretended, by anything that answers the two words (`bravotest heap` does).

**What's written once** (24 December 2026). A dozen things are done at every turn by every
function: letting go of what a place holds, one more holder, the note of a call, putting an
answer where it's wanted, asking Rust. Each is a piece of code at the front of the program's
machine code (`maker.rs`: `Shared`), gone to and come back from, not written out at each of
the thousands of places that need it.

**What isn't asked of Rust** (24 December 2026). Rust still does for machine code what has no
code of its own: comparing texts, a sub-language's word, a record or a list made of something
that isn't worked out yet (until 2 January 2027, any record or list made or let go of). It's
asked as seldom as can be, since asking costs dozens of times what an instruction does. A
`let` outside the functions that's a whole number, a number or a truth plain to see
(`let block = 1024 * 4`) is that value wherever its name stands; other such values (a list
written out, a table of names) are read where they lie, an item of one without the list
being held meanwhile, as is anything read out of a record inside a record. And a sum, an
item or a field in the middle of something bigger (a word's arguments, a text's pieces) is
worked out by instructions before the bigger thing is, in the order written.

**Texts compared and joined** (28 December 2026). A text written out (`"enter"`) is one of
the program's constants, kept once however often it's written and read where it lies.
Something compared with one (`key is "enter"`, `c >= "a"`) is an instruction with the
constant's number in it (`Op::EqC` and five more); two texts compared, and two lists or
records compared for being the same, are the instructions numbers had. For all of them
machine code calls Rust's own comparison straight, with the frame and the places, by an
address it's handed as it's gone into (`Ctx::straight`), and goes by the answer; nothing
is counted, made or let go of. `a & b` is an instruction too, asked of the same function.
Onto a name's own value (`out = out & more`), what's joined on is added where the first
lies, if nothing else holds it, so that a text or a row gathered a piece at a time costs
what's added and not everything gathered so far; where something else holds it (a copy
was kept), a new one is made of both, as before, and the copy is as it was. A row of
pieces (`s = s & line & "\n"`) has each piece worked out first, in the order written,
and then each joined on. The interpreter does the same where there's no machine code.

**`for each change` in machine code** (16 December 2026). A loop that changes each item
of a list where it stands goes round in machine code when the list is one of the
function's own names: the next item is moved out of the list into its place (the list's
own place holds nothing meanwhile) and moved back at the round's end. How the loop stands
(how many items it has taken, whether one is out, how many there were) is kept in three
working places of the frame and not in the interpreter's own notes, so both can go round
it and either can pick up where the other left off. Since 1 January 2027 machine code opens
and ends such a loop too, and leaves it from the middle; the interpreter makes its own notes
of it only when it has to take over inside one, from what's in those three places, and still
puts the item back if the loop is left by a failure. A tree that
is only worked out (`-b.vx`) now says what kind of value it gives where its shape shows
it, so one such tree in a loop no longer makes everything after it the interpreter's.
And looking at something that may be nothing (`if have`, `or else`) is machine code's.

**Small functions written in, and lists in machine code** (18 December 2026). A small
function (up to 160 statements and values, 40 names, and no `for each change`, question,
window or call of itself in it) is written into each function that calls it, two deep:
its names get places of the caller's own, a name it's handed to `change` is the caller's
name itself (when that's a name of the caller's, and no two are the same), what it's
handed is worked out into its places, a `return` is a jump to its end with the answer
where the call's goes, and a `fail` goes to the `try` around the call as it would have.
Its counted values are let go of after it, as its frame's would have been. Nothing of it
is seen: a stop in it names its own line, and a program made to be stepped through has
nothing written in, so each step is where the program says. Machine code now also adds a
whole number, a number or a truth to a list held only there that has room, counts a list
(a text's letters and a table's entries are still the interpreter's to count), reads the
items of a list in a record's field (the field's type says what they are), and sets one,
when the record and the list are each held only there.

**Whole numbers kept in registers** (18 December 2026, later). A whole number an
instruction works out stays in one of six registers kept for the purpose when an
instruction soon after reads it, and in one more where a record is (its fields are in
the same piece of memory, after its count and how many there are: `share::Row`); nothing is
written to the frame until something else may read it there. Before a jump to another
instruction, each place only in a register is written if anything may read it after
(which working places may be read again is followed back through the instructions);
where code is come to from elsewhere, nothing is kept; and an instruction's way back to the
interpreter writes what was only in registers as it began, so the interpreter finds the
frame as the instruction found it. A list in a record's field read only for an item or its
count (`c.quick[i]`) is read where it is, with no holder more and none fewer.

**A loop's own values kept from round to round** (18 December 2026, then). A loop keeps up
to five whole numbers in registers through all its rounds: the ones it uses most, its own
count, end and step weighing most. Every instruction gone to inside a loop says which it
expects in which register, and every way there (a jump, a branch, the instruction above,
the interpreter coming back in) puts them so on its way: writing, moving and loading only
what's needed, and a branch doing it on its own way so the way that doesn't branch keeps
everything. Which places may be read again is followed for every place, a failure reading
only the function's names and what its `try`s read. An instruction reads a whole number
from the register it's kept in and writes its answer straight into the one it's to be
kept in (19 December); bits moved or kept by a count written out, and dividing by a
power of two and what's left over, are one instruction each.

**Shorter machine code, and values made for it** (20 December 2026). Ways back to the
interpreter that write the same registers to memory share the code that does it, each
way back two instructions of its own. A small function is written into another at most
three times outside its loops (as often as it's called inside them), unless it's no bigger
than twelve statements and values: a long function calling the same small one again and
again no longer carries a copy for every call. Together they halved the machine code of
the kernel's parts. And machine code has a function of Rust's make what takes memory
(`native::help`, whose address it's handed): a record, a list or a case made of values
written out, places' values and constants, or a constant by itself, without going back to
the interpreter; the memory it takes is counted as the interpreter counts it, and past
what may be taken without asking, the interpreter makes it and asks. Rust also lets go of
what a place's last holder lets go of, and gives a full list room for more, without machine
code going back: the helper is called keeping every register values are kept in. Machine
code calls a function whose answer is a record into a name's place, adds a record to a
list, and makes room in a working place that held something counted. The interpreter goes
into machine code where three or more instructions in a row have it (following jumps), or
a loop goes round in them, or for a call: in and out again for less costs more than it
saves. A loop with one way out keeps the whole-number fields of a record it uses only by
those fields in places of its own while it goes round (read before, written back after),
which machine code keeps in registers; a `for`'s step written out (or none, which is 1) is
known to its machine code.

What a text *is* stays with the interpreter's own code: joining, comparing, counting
letters, and everything of Theos's own; so do tables, and lists that move to a bigger place.
That was a measured choice: in the program of words and a table under "How fast", about a
fifth of the time is the interpreter finding out what to do, and the rest is the work
itself (the table's keys looked up and compared, memory got and given back, the texts
made), which machine code would do no quicker.

**That code called from machine code** (21 December 2026, late). Machine code used to go
back to the interpreter for each of those; it now calls the interpreter's own code for it
and goes on. Any tree is worked out so (none calls a function of the program's, tries, asks
or waits): a table's entry, texts compared and made, the words for texts, lists and tables,
a question asked of a list, and every sub-language's word that doesn't wait, whoever
answers it (so an app's drawing and the kernel's `firmware` words don't leave machine
code). `try` is begun and ended so; so is a plain instruction that has no machine code as
things stand, and one whose machine code comes to something it doesn't do (a field set in
a record that's held twice): that one instruction is done by the interpreter's code and
machine code goes on at the next. A list held twice, or full, is made the frame's own with
room by Rust. If a tree stops the program part way, what stopped it is kept, and the
interpreter stops with it at that instruction: the same line, the same sentence, and
nothing worked out twice. On the firmware of the test laptop this took the times machine
code is left from 606,751 to 27,020, and the time down by 5 to 12%: being left wasn't
where the time went (`docs/development.md`, "Machine code that needn't be left").

**Which places are read again, said exactly** (22 December 2026, evening). What machine
code may leave in a register and drop depends on which places may be read again. An
instruction that hands a place over to be changed (`add(change names, n)`,
`remove(change l, count(l))`, a value put where an item's number is worked out), and
`show` and `ask`, used to be taken to read every place of the frame, and so did
everything before them: a loop in the same function wrote working values to memory every
round that nothing would read. They now say what they read. A loop beside a `show`, the
ordinary shape of a small program, runs 1.2 to 1.9 times as quick for it (a checksum over
bytes: 65 of the processor's instructions a byte, now 41); the kernel's parts gain
nothing by it. How a `for each change` loop stands (its three places) is read at every
instruction, because a failure, a giving back or a stop anywhere puts the item that's
out back in its list. The watching build of the tests now spoils every place said not to
be read again, so one that is read after all shows.

**A list emptied where it is, `maths`'s words as sums, a pile's top taken off** (27
December 2026, evening). `name = []` and `r.field = []` empty the list that's there where it
is, when nothing else holds it and it hasn't much room (4,096 bytes), and it keeps its room
for what's added next; `clear` does the same. A pile that's filled and emptied over and
over is then one list, where it was a list made and let go of each time. `maths`'s words
that make a number of one number or two are sums, as `machine`'s words for bits are: for
each, machine code calls Theos's own function for the word, the numbers handed over as
they are. And `remove(change l, n)`, with the item's number in a name, is machine code
where that turns out to be the last item. What isn't the usual case (a list held twice, an
item from the middle) Rust does, asked from where machine code is. A PDF's calculated
colour function takes half the time it did for these, and a font's letter three fifths
(`docs/development.md`, "Bravo's machine code made quicker, the second step"). And a whole
number divided by a power of two written out (`x div 256`, `x mod 8`) is the bits moved
down, or the low bits, not a division: the same answer for every whole number, and
quicker where a processor is slow to divide (not on a Raspberry Pi 4, where nothing was
gained).

The two hand over to each other. The interpreter goes
into machine code where two or more instructions in a row have some (`Ins::Native`), and
machine code comes back when it reaches one that neither it nor the interpreter's code
called from it can do (a `fail`, a word that waits, a call handing over part of something),
giving the number of that instruction. It also comes back, at the instruction it couldn't
do, whenever something can't simply be done: a sum past what a whole number holds,
dividing by nothing, an item that isn't there, a loop that has gone round often enough
that whoever runs the program is to be asked whether to carry on. The interpreter then carries that instruction out as it always has, with
every check and every sentence it has. So machine code decides nothing a program can
see: it's only the quick way through what goes right, and a program that goes wrong goes
wrong in the same words on the same line.

What it has to know for that is what kind of value each place of a frame holds. For a
function's own names the checker says (their types). The places the instructions work in
are used for different things at different times, so `maker.rs` follows them
(`follow`): along every way the instructions can be gone through, what each working place
holds at each instruction, and where two ways meet, only what's true of both. Every
instruction that puts anything anywhere is gone through there by name, with no catch-all,
and where nothing can be said (after a failure is caught) nothing is assumed.

How values are laid out in memory is written down for this (`Value` is `repr(u8)`, a
counted value's count comes first) and then looked at, not assumed: `native::layout`
makes a few values and reads where their parts are; if anything isn't where machine code
would look for it, no machine code is made.

On Theos an app can't make memory that can be both written and run. It hands the bytes
of its machine code to the kernel (`call::CODE`), which puts them in memory of the app's
that can be run and can't be written; they stay until the app closes. Off Theos,
`tools/bravotest` asks Linux for such memory. Where there's none to be had, a program
simply has no machine code and runs as before.

**Values and cores.** Lists, tables, records and texts are shared behind the scenes until
one of the sharers changes its own, so each has a count of how many hold it. A count that
several cores may change at once has to be kept in a way that's safe for that, and that
costs: with every count kept so, the four programs under "How fast" took 6% to 32% longer
on one core (measured, 15 December 2026). So a count here (`share.rs`) starts as a plain
number, and is marked the moment before its value is shown to another core; only marked
counts are kept the safe way. A program that never shares work out pays one test of a bit
where it paid nothing (the four programs took the same, to within what two runs differ
by); one that does pays for the values the cores were shown and no others. The other way would have been to copy whatever crosses to another core, which
keeps counts plain but makes handing a long list to four cores cost four copies of it.

What makes sharing safe isn't the counts, though: it's that work which only works values
out can be thrown away. A core's machine has no host (`cores.rs`): it can't show, ask or
keep, and it's given a round's worth of steps at a time. If anything at all goes wrong on
a core (a sum that stops the program, memory, an item that takes longer than a round
allows) the cores' work is dropped and the same work is done the ordinary way on one
core, where what's wrong is found again and said as it always is. So the sharing has no
way to say anything of its own, and nothing it does can be seen.

**A line at a time.** A program can be made *to be stepped through*
(`compile_for(.., stepping: true)`). `lower.rs` then puts one more instruction, `Ins::Line`,
at the start of every statement and at the top of every loop's round, and the checker
keeps, for each function, its names with the place each has in the frame and the lines
it's in sight between (`code::Name`: a name made in a block is out of sight after the
block's `end`, though its place is kept). At `Ins::Line` the interpreter tells whoever
runs the program (`Host::line`) the line, which task has come to it and how many calls
deep it is, and lends it a way to read, while it's there, the names in sight with what
each holds (written as `show` would, cut short at 200 letters) and the calls that led
there, each with its own names. The host may keep the program there as long as it likes;
in Theos it waits on the interpreter's own stack, as a program that has asked something
does, until a button says how to go on.

Whether to stop is `step.rs`'s `Stepper`, shared by the editor and the tests so that a
step means the same in both: *into* stops at the very next line; *over* at the next line
of the same task that's no deeper in calls (so a function the line calls, or everything a
`together` starts, is carried out whole); *out* at the next that's less deep; *on* nowhere;
and a marked line always. When the task it was following is done, the next line of any
task is where it stops. A loop's top is stopped at once more than it goes round: the last
time is where it finds there's nothing left.

A program made this way has no machine code made for it and shares no work out over the
cores, whatever its host asks for, so that a line at a time means what it says. That, and
the extra instruction, is what it costs: the five programs under "How fast" took 1.1 to
13 times as long made this way and never stopped (Raspberry Pi 4; `bravotest bench`,
"stepped": most for the two that are nearly all machine code otherwise). A program made the ordinary way has none of it and is exactly as it was,
which is why Run only makes a program this way when a line is marked.

`tools/bravotest` holds every program it runs against the same program made to be stepped
through and looked at, at each of its first four thousand lines, everything in sight and
every call: it must show the same. The programs in `tests/step` are each stepped through
as the `.steps` file beside them says, and what was seen at each stop is held against the
`.stepped` file. `bravotest step FILE` steps through a program at the keyboard.

The interpreter keeps the promise that nothing else can go wrong with three limits of its
own. It counts how many calls are inside each other, and stops a program that passes ten
thousand (a function calling itself for ever) with a sentence. It never follows a value
down with calls of its own to throw it away, compare it or show it, since a program may
build a tree a million levels deep. And it asks its host before the program makes anything
big, and every so often otherwise, whether there's the memory and whether to carry on.

## How fast

Measured on a Raspberry Pi 4 (15 December 2026, late) with `bravotest bench`: five programs, four
of them also written in Rust and built with full optimisation. "As a tree" is the
interpreter as it was on 14 December; "as instructions" is the interpreter alone, with no
machine code.

| | With machine code | As instructions | As a tree | Rust | Times slower than Rust |
|---|---|---|---|---|---|
| The 27th Fibonacci number the slow way (calls, whole-number sums) | 19.8 ms | 132 ms | 154 ms | 2.8 ms | 7 |
| Three functions called 300,000 times each (handed a list, a record, three whole numbers) | 47 ms | 394 ms | | | |
| The primes below 300,000 (loops, a long list) | 81 ms | 175 ms | 277 ms | 1.9 ms | 42 |
| A hundred balls bouncing for 2,000 steps (records changed in place, numbers) | 25 ms | 153 ms | 190 ms | 1.4 ms | 18 |
| A sentence's words counted 20,000 times (texts, a table) | 449 ms | 440 ms | 446 ms | 59 ms | 8 |

Calls in machine code made the first more than six times quicker than it was that
morning (126 ms), and the second, which is the commoner kind of program, eight times
quicker than the interpreter alone. The balls' row was measured again on 16 December,
when a loop that changes a list's items (`for each change`) went into machine code: 65 ms
before. Loops over numbers, lists and records are within about 40 times of Rust, from 90
to 140 times as a tree. It still does nothing for
a program that's mostly texts and a table (the last), for the reason under "Machine
code": most of that program's time is the work itself. On Theos itself (the Pi's image in
the test machine, 15 December) a function counting primes below 92,000 took 59 ms with
machine code and 742 ms the day before without.

Work shared out over the Pi's four cores (`bravotest cores`, 15 December 2026, before
there was machine code; the same program with sharing off for the middle column):

| | Four cores | One core | Times quicker |
|---|---|---|---|
| A question asked of 20,000 items, a function with a loop of 300 rounds for each (twice: to sort by, and to give) | 222 ms | 846 ms | 3.8 |
| Four tasks under `together`, each counting primes in its own range | 286 ms | 1019 ms | 3.6 |
| A question asked of 400,000 numbers with only a sum and two comparisons for each (the list's making, which isn't shared, is most of it) | 203 ms | 268 ms | 1.3 |

What's left of the speed, in order:

1. **More of a program as machine code.** Done: calls from machine code to machine code,
   texts, lists, tables and records handed about, `for each change`, small functions
   written into their callers, and whole numbers kept in registers between instructions
   and through a loop's rounds. And (21 December 2026, for the kernel's parts): `when` on
   a choice that holds values, and a case that holds nothing made, a choice being held
   as a record is; calls that hand something over to be changed, made by machine code
   itself (the places handed over are opened just before the call, and moved in and back);
   an item of a list that's an item itself (`a.rows[i][j]`); a function with more than 150
   names of its own sharing places among names never in sight together, and fewer small
   functions written into a big one, so that no function's frame is too big for machine
   code to reach (250 places); and Rust handing a part something to change, rather than a
   copy (`run::call_changing`): the ACPI interpreter's methods 8 times quicker.
   And (21 December, night): `machine`'s 64-bit words (`add64`, `sub64`, `mul64`, `below64`,
   `shift_down`) as instructions of their own; adding to a list that's a record's field;
   the last item taken off; texts joined (made by Rust for machine code); `count` known to
   be a whole number.
   Left: words that whoever runs the program answers (the kernel's `firmware`, an app's
   window and files), which machine code can't call yet; `try ... else`; a table's entry
   read; a record's field and a list's item *written* when what's written is counted;
   texts compared. Each widens what's covered; none needs anything of the language changed.
2. **Its own optimiser.** Closing the last of the gap on Theos itself is the long part:
   years of work for C's and Rust's compilers, and now the way: Theos's kernel is to move
   into Bravo (decided 18 December 2026), a part at a time, each only once it's as quick
   as the Rust it replaces. (A translator from Bravo to Rust stood here; it was dropped on
   16 December, as it would have tied Theos to Rust's compiler for good.)

**The first part of the kernel in Bravo** (18 December 2026, night): the deflate unpacker,
`tools/bravotest/tests/engine/inflate.bravo`, byte for byte as `src/flate.rs`, timed by
`bravotest engine` on the Pi 4 (77 KB of text):

| | Bravo with machine code | Bravo, the interpreter alone | Rust | Times slower than Rust |
|---|---|---|---|---|
| That morning | 132 ms | 155 ms | 0.54 ms | 246 |
| With `machine`'s words for bits, a field's list and adding to a list as instructions and machine code | 64 ms | 111 ms | 0.53 ms | 121 |
| The same, timed as the tool does now (the quickest of five runs) | 64.9 ms | 104.5 ms | 0.52 ms | 126 |
| With small functions written into their callers | 35.7 ms | | | 65 |
| And adding to a list and `count` in machine code | 29.0 ms | | | 56 |
| And a list in a record's field known to be one, so machine code reads its items | 15.8 ms | | | 30 |
| And an item of a record's list set by machine code (the last, 18 December) | 10.7 ms | 75 ms | 0.53 ms | 20 |
| The same on today's text (80 KB: this description grew) | 10.5 ms | 76 ms | 0.53 ms | 20 |
| With whole numbers kept in registers between instructions | 8.0 ms | | | 15 |
| And a field's list read for an item or its count as one, values handed over read in place, lists of numbers let go of at once | 6.8 ms | 76 ms | 0.54 ms | 12 to 13 |
| With a loop's own values kept from round to round (82 KB of text now) | 6.5 ms | 75 ms | 0.54 ms | 12 |
| With instructions reading and writing the kept registers themselves, and bits and dividing by a power of two as one instruction (19 December) | 5.6 ms | 75 ms | 0.54 ms | 10 |
| With its bytes in lists of bytes, a byte each (84 KB of text now) | 3.9 ms | 75 ms | 0.59 ms | 7 |
| The same on today's text (87 KB) | 4.1 ms | 82 ms | 0.58 ms | 7 |
| With its code tables in lists of 32-bit numbers, four bytes each (19 December, night) | 3.8 ms | 83 ms | 0.58 ms | 7 (6.6) |

A program is made ready on the computer it's starting on (read, checked, turned into
instructions, then machine code for that processor), and `bravotest engine` says how long
that takes: the unpacker's 452 lines 3.7 ms and 4.6 ms (68 KB of machine code), the
Calculator's 833 lines 11.3 ms and 9.3 ms (92 KB), best of five on the Pi 4 (19 December).
Kept as bytes (`image.rs`: 89 KB and 143 KB), they're read back, machine code put in place,
in 0.5 ms and 1.5 ms. On Theos the Calculator takes 41 ms to make ready (in the test
machine at a Pi 4's speed) and 2.7 ms when it's opened again, Theos having kept it
(`call::KEEP`, until it restarts; in the PC test machine, emulated, 1.7 s and 0.19 s).
Nothing made is kept on a drive: it would have to be sealed with a key the drive doesn't
hold, so that a file changed there could never run as the program.

(The second, third and fourth rows after the first two were single runs.) The rest, from
the same tool: long runs in 1.9 to 2.0 ms (7 times Rust, from 29 that morning), the bytes
that don't pack in 0.8 ms instead of 3.0. Making each instruction's checks once before a
loop was measured first and not built: with the checks skipped altogether it was 6.4 ms;
so was keeping a list's count in a register through a loop (its loads were 3% of the
time). Then the unpacker's bytes went into lists of bytes, a byte each (long runs 1.1 ms,
4 times Rust; the bytes that don't pack 0.3 ms). What's left is still mostly loads: a byte
read back just after it's written (which Rust's waits on too), the code tables (whole
numbers, sixteen bytes an entry), and places read again where loops meet
([development.md](development.md), "Lists of bytes, a byte each").

The interpreter's limits in Theos today: ten thousand calls inside each other, a thousand
tasks at once, and 256 MB of things before a program is stopped. The first two catch a
program that calls itself, or starts things, for ever; the third keeps one that never
stops making things from taking the computer's memory.

## Order of work

1. **Done:** the language itself, off Theos: reader, formatter, checker, interpreter, and
   `tools/bravotest` (804 checks: 98 programs run and held against what they should show,
   each also in the standard form, each with machine code held against the interpreter
   alone, each kept as bytes and read back (its machine code put somewhere else) and held
   against the same, each leaving nothing held when it's over, each made to be stepped through and
   looked at line by line, and those whose work goes to the cores held against the same
   on one core; 9 programs stepped through, with
   what's seen at each stop; Theos's own apps written in Bravo run as their scripts say;
   492 mistakes each turned down with its own sentence;
   every program in the guide and every word of the language being in it; programs
   nested too deeply to follow; programs that call themselves for ever, take all the
   memory or never end; 30,000 damaged programs).
2. **Done:** on Theos, Bravo's editor to write, check and run programs kept in Theos
   storage, and the Terminal to run them from ([features.md](features.md), "Bravo and the
   Terminal"). Tried in the test machine as a PC and as a Raspberry Pi; not yet on a real
   one.
3. **Begun:** the sub-languages. `graphics`, `store`, `time` and `sound` are made, `data`
   has its first words, and `game` and `game3d` a first version (blocks and balls on the
   mathematics core's solid bodies, scenes as words: [games.md](games.md), which also has
   the order of work towards a game studio); `machine` is designed. Next for them:
   pictures for a game's things, charts, `machine`.
4. **Done, a first version:** programs that reach the world (`ask`, files of their own, the
   clock, notes), programs in the Applications menu with a window of their own, and apps:
   `state` and a window described in terms of it, with labels, buttons, lines to type on,
   boxes of several lines, boxes to tick, sliders, lists to pick from, canvases to draw on
   that follow the pointer, pictures from files, things done by the clock, menus, dialogs
   and more windows than one.
5. **Done, a first version:** room for bigger programs: a program in several files,
   questions asked of lists (`from ... where ... sort by ... select`), and functions that
   work on a list of anything (`any T`).
6. **Done:** the guide, in Theos itself ([bravo-guide.md](bravo-guide.md): Bravo's Help
   button, F1 on a word).
7. **Done, a first version:** several things at once. The program as instructions
   (`lower.rs`), tasks on them (`together`), and work that only works values out shared
   over every core (questions asked of lists, and such tasks). Next for it: loops that
   change each item of a list by itself, and a way for a program's writer to see what was
   shared out.
8. **Done:** one of Theos's apps rewritten in Bravo (the Calculator, then the Game
   Studio). The translator to Rust that stood here is dropped (16 December 2026). Then the
   Clock (19 December), and Notes, Contacts and the Calendar (20 December), with the box
   they write in (`apps/bravo/writing.bravo`).
9. **Begun:** Bravo's own compiler in Theos. Machine code is made, for the PC and for ARM,
   from the instructions for sums, comparisons, bits, loops, plain values in lists and
   records, calls of the program's own functions, `for each change`, and texts, lists,
   tables and records handed about; the rest is still the interpreter's ("How it's built",
   "How fast"). **Then the kernel** (decided 18 December 2026): Bravo grows what a
   kernel needs and an optimiser, and Theos's kernel moves into it a part at a time; the
   first part, the deflate unpacker, runs byte for byte as the Rust one ("How fast"), small
   functions are written into their callers, and whole numbers are kept in registers
   between instructions and, a loop's own, from one round to the next, which instructions
   read and write where they are, and lists of bytes are held a byte each, and lists of
   16- and 32-bit numbers two and four bytes each (the unpacker's code tables). Next:
   registers for a whole function, and numbers (not only whole numbers) kept in them.
10. **Done, a first version:** tools for the writer: a program gone through a line at a
   time, with what its names hold and how it got there, and lines marked to stop at ("How
   it's built", "A line at a time"). Still to come here: a written definition of the
   language with a version 1 that programs can rely on.
11. The visual builder: screens first, then blocks for code.
12. **Begun: made ready once, ahead of time** (asked for 19 December 2026: ahead-of-time
   compilation and caching as a capability, where it helps). Done: a program made ready
   (checked, as instructions, machine code and all) is kept as bytes (`image.rs`) and
   read back, its machine code put anywhere; Theos keeps it for the app until it restarts,
   so a program opened again starts without being made again (the Calculator 41 ms, then
   2.7 ms, on a Pi 4's speed). And (19 December) **the kernel's parts in Bravo made ready
   when the kernel is built**, machine code and all, by `bravoc` (`tools/bravotest`), for
   either processor on either (the PC's is made on the Pi), with the layout of values it
   was made for kept in the bytes: the kernel uses the machine code only where its own
   values are laid out the same. The kernel has no compiler: only what runs a program made
   ready, and calls one of its functions as Rust calls a function (`run::call`, or
   `run::call_keeping`, which keeps the program's constants from one call to the next). The
   parts are the EDID reader, the alarms, the days, the towns with the sun and the moon,
   the keys with the 40 keyboard layouts, the SMBIOS reader, Later.txt, People.txt,
   contacts, the sensor chips, the battery's figures, spelling's suggestions, the fuzzy
   matching, the search's ranking, Notes, the Calendar, the processor's and thermal packages,
   the screen's brightness levels, the firmware's devices and ACPI tables, the network's
   words, email's headers and the settings (`src/parts/`), whose machine code the kernel carries apart, once, among its own code.
   The kernel asks one with values (`parts::ask`), checked against the types its function
   takes (a `list of byte` from whole numbers from 0 to 255); apps ask a few of them through
   the kernel (`call::PART`). Next, each when it measures as worth it: Theos's own
   programs made ready when Theos is built, so their first opening is quick too (once
   that costs more than about 50 ms on a Pi 4); programs kept on the drive between restarts, once there's a key the drive
   doesn't hold to seal them with (the security chip: a changed file must never run as a
   program); and, what making it on the computer itself allows and building ahead can't,
   machine code made for that very processor (wider instructions where it has them), made
   while it's idle and kept.

The project's whole status and to-do list: [STATUS.md](../STATUS.md).
