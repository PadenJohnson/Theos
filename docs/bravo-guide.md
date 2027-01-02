# Bravo: the guide

Bravo is the language Theos programs are written in. This guide is in Theos itself (in
Bravo, the **Help** button or F1) and in the project's documents; it's the same text in
both. Every whole program in it is run through the checker whenever Theos is tested, so
what's shown here works.

## Start here

Open **Bravo** (Applications, More). **New program** starts one with a few lines to try.

- **Run** (F5) runs the program. What it shows, draws or asks appears under it.
- **Stop** (Esc) stops it.
- **Step** (F10) runs it a line at a time, so you can see what it does and what its names
  hold on the way: "A line at a time", further down.
- **Check** lists everything that's wrong, each with its line; a click goes to the line.
  A red mark beside a line means the checker has something to say about it.
- **Tidy** puts the program in Bravo's one standard form.
- **Menu** puts the program in the Applications menu, under My programs.
- **Help** opens this guide. With the caret on a word, F1 goes to that word.

```bravo
function main()
    show "Hello from Theos!"
end
```

A program starts at `function main()`. One statement to a line; a block opens with a word
(`function`, `if`, `while`, `for`) and closes with `end`. `--` starts a comment.

## Names and values

`let` names a value that stays. `var` names one that changes.

```bravo
function main()
    let name = "Ann"
    var count = 3
    count = count + 1
    show "{name} has {count} apples"
end
```

- `whole`: a whole number. `42`, `-7`, `1_000_000`
- `number`: a number with a fraction. `2.5`, `1e9`
- `truth`: `true` or `false`
- `text`: words between quotes. Inside a text, `{...}` holds anything worked out and put
  there. `\n` is a new line, `\"` a quote, `\{` a brace.
- `list of T`: things in order, counted from 1. `[1, 2, 3]`
- `table of K to V`: a value for each key. `["Ann": 31]`, and `[:]` for an empty one
- `maybe T`: a `T`, or `nothing`

The type is worked out from the value. Write it when the value doesn't say:
`var best: maybe whole = nothing`, `let none: list of text = []`.

A whole number becomes a number where one is wanted. Nothing else changes type by itself:
`round(x)`, `floor(x)` and `ceiling(x)` make a number whole, `text(x)` makes a text of
anything, `whole("12")` and `number("2.5")` read a text (as maybes: not every text is one).

## Sums and comparing

- `+` `-` `*`: on two wholes or two numbers
- `/`: division, always a number (`7 / 2` is `3.5`)
- `div` `mod`: whole division and what's left (`7 div 2` is `3`, `7 mod 2` is `1`)
- `&`: joins two texts, or two lists
- `is` `is not`: the same, or not (on anything)
- `<` `<=` `>` `>=`: on two wholes, two numbers or two texts
- `and` `or` `not`: on truths
- `or else`: a maybe's value, or a fallback

`=` only ever sets something. To compare, write `is`.

## Deciding and repeating

```bravo
function main()
    let age = 12
    if age < 13 then
        show "a child"
    else if age < 20 then
        show "a teenager"
    else
        show "grown up"
    end

    var n = 1
    while n < 100
        n = n * 2
    end
    show n

    repeat 3 times
        show "hip hip"
    end
    for i from 1 to 10 step 3
        show i
    end
    for each word in ["red", "green", "blue"]
        if word is "green" then
            skip
        end
        show word
    end
end
```

`leave` goes out of a loop; `skip` goes on to its next round.

## Lists and tables

```bravo
function main()
    var names = ["Carl", "Ann"]
    add(change names, "Ben")
    sort(change names)
    show names
    show names[1]
    show count(names)
    names[2] = "Bea"
    remove(change names, 3)
    show contains(names, "Ann")

    var ages = ["Ann": 31, "Bea": 7]
    ages["Carl"] = 64
    show ages["Ann"] or else 0
    for each name, age in ages
        show "{name} is {age}"
    end
end
```

Whatever changes a list or a table says `change` before it, so a line that changes
something always shows that it does. `ages["Ann"]` is a maybe: there might be no Ann.

A `list of byte` is a list of whole numbers from 0 to 255 kept a byte each, where a list
of whole numbers takes sixteen bytes an item: for files, pictures and anything else that's
bytes. Its items are whole numbers as they're read; one put in that isn't from 0 to 255
stops the program. It goes where a list of whole numbers is wanted (as a copy), and
`bytes(list)` makes a list of whole numbers one.

A `list of int16` and a `list of int32` are the same for bigger numbers: from -32768 to
32767 kept two bytes each, and from -2147483648 to 2147483647 kept four bytes each (sound's
samples, a table of codes, anything that's many numbers of a known size). `int16s(list)` and
`int32s(list)` make a list of whole numbers one of them, and `[...]` does where one is
wanted.

## Something that might be nothing

```bravo
function main()
    let found = find(["a", "b", "c"], "b")
    if have place = found then
        show "at {place}"
    else
        show "not there"
    end
    show whole("12") or else 0
end
```

A `maybe` has to be looked at before it's used: with `if have`, which names the value
when there is one, or with `or else`, which gives a fallback.

## Records and choices

```bravo
record Item
    name: text
    price: number
    count: whole = 1
end

choice Shape
    disc(radius: number)
    box(wide: number, tall: number)
    dot
end

function area(s: Shape) returns number
    when s
        is disc(r)
            return pi * r * r
        is box(w, t)
            return w * t
        is dot
            return 0
    end
end

function main()
    var milk = Item(name: "Milk", price: 1.25)
    milk.count = 2
    show milk.price * milk.count
    show area(box(2, 3))
end
```

A record is things with names; a field can say what it starts as. A choice is one of
several cases. `when` must answer every case (or have an `else`), so a new case can't be
forgotten somewhere.

## Functions

```bravo
function double(n: whole) returns whole
    return n * 2
end

function tidy_up(change names: list of text)
    sort(change names)
end

function share(amount: whole, between: whole) returns whole can fail
    if between is 0 then
        fail "nobody to share with"
    end
    return amount div between
end

function main()
    show double(21)
    var names = ["b", "a"]
    tidy_up(change names)
    show names
    show try share(10, 0) else -1
    try share(10, 0) else
        show "couldn't: {problem}"
    end
end
```

A function looks at what it's given. To change the caller's variable, the parameter says
`change`, and so does the call. A function that might not manage says `can fail` and
stops with `fail "why"`; whoever calls it answers with `try ... else`.

One thing for speed: in a line like `show_all(names, try add_one(change names))`, the first
call is handed `names` before the second changes it, so Bravo copies the list for the
second to change. Nothing goes wrong, but with a big list in a loop it's slow. Do the
changing on a line of its own first.

A function for lists of anything says `any` and a name where the type would be:

```bravo
function last_of(items: list of any T, fallback: T) returns T
    if count(items) is 0 then
        return fallback
    end
    return items[count(items)]
end

function main()
    show last_of([3, 1, 4], 0)
    show last_of(["a", "b"], "none")
end
```

## Questions asked of lists

```bravo
record Member
    name: text
    age: whole
    paid: truth = false
end

function main()
    let members = [
        Member(name: "Dora", age: 41, paid: true),
        Member(name: "Ann", age: 12),
        Member(name: "Carl", age: 67),
    ]
    show from m in members select m.name
    show from m in members where not m.paid sort by m.name select m.name
    show count(from m in members where m.age >= 18)
end
```

`from m in list` goes through the list, each item in turn being `m`. `where` keeps some,
`sort by` puts them in order, `select` says what to make of each. All three are optional
and come in that order. The answer is a list. A long question goes in brackets, a part to
a line.

## Asking

```bravo
function main()
    let name = ask("What's your name?")
    let age = whole(ask("How old are you?")) or else 0
    show "Hello, {name}. Next year you'll be {age + 1}."
end
```

`ask` shows the question and waits; what's typed comes back as a text.

## Sub-languages

A line at the top of the program brings in the words for one kind of work. Without the
line those words are yours to use as names.

- `use graphics`: drawing, things that move, the keys and the pointer
- `use store`: keeping things from one run to the next
- `use time`: the date, the time, waiting
- `use sound`: notes and tunes, words read aloud, and dictation
- `use data`: sums over lists of numbers
- `use game`: games in a flat world, where things fall, roll and bump into each other
- `use game3d`: the same, in space
- `use machine`: the computer itself: bits, bytes, files of other makes

## Drawing

```bravo
use graphics

function main()
    paper(320, 200)
    background(colour(24, 28, 44))
    ink(yellow)
    circle(160, 100, 40)
    ink(white)
    write("Sun", 140, 150)
end
```

The paper is measured in dots from its top left corner: x to the right, y down.

For things that move, draw a frame, call `next_frame()`, and draw the next:

```bravo
use graphics

function main()
    var x = 20.0
    while x < 300
        background(white)
        ink(red)
        circle(x, 100, 12)
        if key("space") then
            x = 20
        end
        x = x + 2
        next_frame()
    end
end
```

While a program that draws is running, the keys are the program's; Esc stops it.

A **picture from a file** goes on the paper by its name: one in the program's own folder
(where `keep` and `write_file` put things), or any picture in Theos storage, so a photo's
name will do. `picture` draws it at its own size, `picture_sized` at the size you say.
A program can ask first whether the picture is there: its width is 0 when it isn't.

```bravo
use graphics

function main()
    paper(320, 200)
    if picture_wide("sunset.jpg") > 0 then
        picture_sized("sunset.jpg", 10, 10, 300, 180)
    else
        write("There's no picture called sunset.jpg here.", 10, 90)
    end
end
```

## Keeping things

```bravo
use store

function main()
    let runs: whole = kept("runs") or else 0
    keep("runs", runs + 1)
    show "This program has been run {runs + 1} times."
end
```

`keep(name, value)` keeps a value of any type; `kept(name)` gives it back as a maybe (the
program says the type where it uses it). They go in a folder of the program's own,
Documents, Bravo, and the program's name, as text files anyone can read. A program can
write in no other folder.

Three words reach past it, to look and not to change. `files_of(kind)` gives the names of
the files of a kind anywhere in Theos storage, the newest first: `"pictures"`, `"films"`,
`"sounds"`, `"documents"` or `"pdfs"`. That's what an app shows to choose from. A file is
known by its name from then on: `picture` draws one, and `open_file(name)` opens one in
the app that opens such files, as a double click in Files does (it says whether there was
such a file). And `pdf_words(file)` gives the words on a PDF's pages, a maybe: nothing if
the file can't be read as a PDF.

```bravo
use store

function main()
    for each name in files_of("pdfs")
        if have words = pdf_words(name) then
            let rows = split(words, "\n")
            show "{name}: {count(rows)} lines"
        else
            show "{name} can't be read"
        end
    end
end
```

What `pdf_words` gives is lines, with tabs between each one's parts: `title` and the
file's title (if it has one); `page` and a page's number, before its lines; an empty line
where there's a gap down the page; and for each line of words the size of its letters,
where it starts and where it ends across the page (all three in tenths of a dot, a
seventy-second of an inch), and the words. So a program can tell a heading from what's
under it, and a line that was broken to fit from one that ends. Theos's own Pinch takes a
recipe out of a web page kept as a PDF that way.

## Games

`use game` gives the program a world. Things in it are solid: they fall, slide, roll,
stack and bounce by themselves. The program makes them, pushes them, and asks what
touches what. Each time round its loop it calls `advance()`, which moves the world on a
fiftieth of a second, and `draw()`, which puts the world on the paper.

```bravo
use graphics
use game

function main()
    paper(480, 300)
    let ground = block("ground", 240, 290, 480, 20)
    fixed(ground)
    paint(ground, green)
    for i from 1 to 4
        let brick = block("brick", 340, 282 - i * 26, 40, 24)
        paint(brick, orange)
    end
    let hero = ball("hero", 80, 200, 14)
    paint(hero, blue)
    var score = 0
    while true
        if key("left") then
            push(hero, -12, 0)
        end
        if key("right") then
            push(hero, 12, 0)
        end
        if key("space") and on_ground(hero) then
            push(hero, 0, -260)
        end
        advance()
        score = score + count(touching(hero, "brick"))
        background(colour(214, 232, 250))
        draw()
        ink(black)
        write("Bumps: {score}", 10, 8)
        next_frame()
    end
end
```

Every thing has a kind, a word of your own (`"brick"`), and `touching(hero, "brick")`
gives the bricks the hero met. A thing is a value of type `Thing`: name it, hand it to
functions, keep it in lists.

How a thing behaves is said once, when it's made:

- `fixed`: it never moves (the ground, a wall)
- `upright`: it never turns (a figure that stays on its feet)
- `ghost`: other things pass through it, and you're still told what touches it (a coin)
- `driven`: it goes as the program says and pushes what it meets (a lift, a bat)

```bravo
use graphics
use game

function main()
    gravity(0, 0)
    let cart = block("cart", 40, 150, 30, 30)
    upright(cart)
    for i from 1 to 5
        let coin = ball("coin", 60 + i * 70, 150, 8)
        ghost(coin)
        paint(coin, yellow)
    end
    var got = 0
    while count(things("coin")) > 0
        go(cart, 0, 0)
        if key("right") then
            go(cart, 150, 0)
        end
        advance()
        for each coin in touching(cart, "coin")
            take_away(coin)
            got = got + 1
        end
        background(white)
        draw()
        next_frame()
    end
    show "All {got} coins."
end
```

`gravity(0, 0)` makes a world seen from above, where nothing falls. `go` sets how fast a
thing goes; `push` adds to its speed (a kick, a jump).

The whole world can be written as words with `scene()` and made again with
`load_scene(words)`; with `use store` that's a level kept in a file.

`use game3d` is the same world with depth: x across, y away from you, z up, and one more
number wherever there's a place, a size or a speed. `eye` says where you look from.

```bravo
use graphics
use game3d

function main()
    let ground = block("ground", 0, 0, -10, 700, 700, 20)
    fixed(ground)
    paint(ground, green)
    for i from 1 to 4
        let crate_one = block("crate", 120, 0, i * 42 - 21, 40, 40, 40)
        paint(crate_one, brown)
    end
    let hero = ball("hero", -150, 0, 20, 20)
    paint(hero, red)
    eye(0, -520, 300)
    look_at(0, 0, 40)
    while true
        if key("left") then
            push(hero, -10, 0, 0)
        end
        if key("right") then
            push(hero, 10, 0, 0)
        end
        if key("up") then
            push(hero, 0, 10, 0)
        end
        if key("down") then
            push(hero, 0, -10, 0)
        end
        advance()
        draw()
        next_frame()
    end
end
```

## Several things at once

Some programs have more than one thing going on: a guard walks his rounds while a clock
counts down and the player is asked something. Each of those is easy to write as a
function with a loop of its own. `together` starts several functions at once:

```bravo
use time

function count_down(from: whole)
    for n from from to 1 step -1
        show "{n}..."
        wait(1)
    end
    show "Go!"
end

function patrol(name: text, rounds: whole)
    repeat rounds times
        show "{name} goes left"
        wait(1.5)
        show "{name} goes right"
        wait(1.5)
    end
end

function greeting() returns text
    let name = ask("Who goes there?")
    return "Pass, {name}."
end

function main()
    together
        count_down(5)
        patrol("The guard", 2)
        let said = greeting()
    end
    show said
end
```

Each line under `together` is a call of one of your own functions. They all start, and the
program goes on after the `end` when every one of them is done. A line can name what its
function gives back (`let said = greeting()`); the name is there after the `end`.

They take turns. One goes until it comes to a word that waits, then the next has its turn:

- `wait(seconds)`, `next_frame()` and `ask(question)` always let the others go on;
- `note(...)` does when the line of notes is full.

So the countdown's second and the guard's second and a half go by at the same time, and
the question waits for its answer without stopping either. Because only one of them is
ever going at any instant, nothing gets muddled: the program does the same every time.

Each function has its own variables, and is handed values as always. What they share is
what the whole program shares: the paper, a game's world, what's kept, the sound. In a
game that's how they work together. One function is the game itself (the keys, `advance()`,
`draw()`, `next_frame()`); another moves a lift up and down; another plays the tune:

```bravo
use graphics
use game
use time
use sound

function play(hero: Thing)
    while true
        if key("left") then
            push(hero, -12, 0)
        end
        if key("right") then
            push(hero, 12, 0)
        end
        advance()
        background(white)
        draw()
        next_frame()
    end
end

function lift(platform: Thing)
    while true
        go(platform, 0, -40)
        wait(2)
        go(platform, 0, 40)
        wait(2)
    end
end

function tune()
    while true
        for each name in ["C4", "E4", "G4", "C5"]
            note(name, 0.25)
        end
    end
end

function main()
    paper(480, 300)
    fixed(block("ground", 240, 290, 480, 20))
    let platform = block("lift", 380, 250, 90, 10)
    driven(platform)
    let hero = ball("hero", 120, 200, 14)
    together
        play(hero)
        lift(platform)
        tune()
    end
end
```

Good to know:

- A function that never comes to a word that waits (a long sum) finishes before the
  others go on; unless all of them only work values out, when each gets a core of its own
  (the next part).
- When several of them draw, each ends its turn with `next_frame()`; the picture is shown
  once they all have.
- If something goes wrong in one of them, the whole program stops, with the line.
- Under `together` a function can't be handed something to `change`, and a function that
  `can fail` can't be started (start one that deals with the failure itself). A function
  started this way can start others with a `together` of its own.

## Big work, on every core

A computer's processor has several cores, each of which can work at the same time as the
others. Bravo uses them for you. There is nothing to write: when work can be shared out
over the cores without anything coming out differently, it is.

That takes work that **only works values out**. A function does if it's handed values and
gives one back, and that's all: it changes nothing it's handed (no `change`), shows
nothing, asks nothing, draws nothing, keeps nothing, waits for nothing, uses no `random`,
and calls only functions that are the same. What such a function gives depends only on
what it's handed, so it makes no difference which core works it out, or when.

Two things are shared out. The first is **a question asked of a long list**, when what it
asks of each item only works values out. Each core takes some of the items, and the
answers are put together in the list's order:

```bravo
function score(word: text) returns whole
    var total = 0
    for each letter in split(lower(word), "")
        total = total + (find("abcdefghijklmnopqrstuvwxyz", letter) or else 0)
    end
    return total
end

function main()
    let words = split("the quick brown fox jumps over the lazy dog", " ")
    show from w in words sort by score(w) select "{w}: {score(w)}"
end
```

With nine words it's done on one core: waking the others would take longer than the work.
With thirty thousand it's shared out. The program is the same.

The second is **tasks under `together`**, when each is such a function. Instead of taking
turns, each is given a core of its own:

```bravo
function primes_between(low: whole, high: whole) returns whole
    var found = 0
    for n from low to high
        var prime = n > 1
        var d = 2
        while prime and d * d <= n
            if n mod d is 0 then
                prime = false
            end
            d = d + 1
        end
        if prime then
            found = found + 1
        end
    end
    return found
end

function main()
    together
        let first = primes_between(1, 50000)
        let second = primes_between(50001, 100000)
    end
    show first + second
end
```

What comes out is exactly what one core would give: the same answers in the same order,
and if something goes wrong part way (a sum divided by zero for the thousandth item), the
same sentence about the same line. A program can't tell how many cores it ran on.

A loop isn't shared out: each round of a loop can change what the next one sees. Where
each item is worked on by itself, say it as a question (`from ... select ...`).

## The computer itself

`use machine` is for bits and bytes: what files of other makes are written in. A row of
bytes is a `list of byte` (a list of whole numbers will do where one is taken), so
everything a list can do, bytes can.

```bravo
use machine

function main()
    -- Two bytes that mean 258 with the lowest first, as PCs keep numbers.
    let row: list of byte = [2, 1, 72, 105]
    show unsigned(row, 1, 2)
    show text_at(row, 3, 2)
    show bytes_of(258, 2) & bytes_of_text("Hi")
    show bits_and(12, 10)
    show low_bits(300, 8)
    show "{cores()} cores"
end
```

`read_bytes(file)` gives a file's bytes (or nothing, if there's no such file) and
`write_bytes(file, bytes)` writes one, in the program's own folder. `unsigned` and
`signed` read so many bytes as a number with the lowest first; `unsigned_big` and
`signed_big` with the highest first. `count_ones` says how many of a number's bits are 1,
`first_one` and `last_one` where the lowest and the highest of them are (counted from 0);
`crc32c_over`, `crc32_over` and `crc16_over` are the checksums that drives and files
carry, worked out over as many bytes as you say. `sha256_of`, `aes_locked`, `aes_opened` and
`bytes_xor` are what locks are made of: a fingerprint of some bytes, sixteen bytes at a time
locked or opened with a key, and two rows of bytes joined either-but-not-both. `cores()`, `memory()`, `memory_free()` and
`battery()` say what the computer has.

## Apps

A program that begins `app "Name"` is an app: it has no `main`, but a `state` (what it
remembers) and a `window` that says what's on the screen in terms of the state.

```bravo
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

The window is described, not built: whenever a button has been pressed, the description
is carried out again, so what's on the screen always follows from the state. Anything
Bravo can do can be used in a description: `if` to put something there only sometimes,
loops to make a row for every item of a list.

```bravo
use store

app "List"

state
    items: list of text = kept("items") or else []
    typed: text = ""
end

window "List: {count(items)}"
    column
        row
            field "New" into typed
            button "Add" does
                add(change items, typed)
                typed = ""
                keep("items", items)
            end
        end
        for i from 1 to count(items)
            row
                label items[i]
                button "Remove" does
                    remove(change items, i)
                    keep("items", items)
                end
            end
        end
    end
end
```

Only what a button `does` may change the state. Functions don't see the state: a button
hands them what they need. Tab goes from one line to type on to the next; Enter presses
the first button after the line.

**An app is as it was when it's opened again.** Theos keeps what the state remembers as
the app is used (a moment after each thing done, and at closing), and the next time the
app is opened from the Applications menu it starts where it was. Nothing has to be saved
for that, and nothing is lost if the power goes. Something that should start afresh every
time is marked `fresh`:

```bravo
app "Counter"

state
    count: whole = 0
    fresh typed: text = ""
end

window "Counter: {count}"
    column
        field "A note" into typed
        button "One more" does
            count = count + 1
        end
    end
end
```

Close this with the count at 7 and open it again: it's at 7, and the line to type on is
empty. (`keep` and `kept` are still there, for something kept under a name of its own.
An app run from where it's written, to try it, starts as it's written each time.)

What's kept is a file of words in the program's folder, `As it was.txt`, a line for each
thing of the state. When a program is changed, its app still opens: a thing that's no
longer of the kind the program gives it starts as the program says. And if an app stops
as soon as it's opened with what it remembered, before anything is done in it, Theos sets
that aside (the file goes to the Recycle bin, with a note at its top) and says so: the
next time, the app starts as it's written.

There's more a window can have. A **list to pick from** keeps which of its words is
picked in a whole number of the state (0 while none is). Something can be done **by the
clock**. A **canvas** is a picture drawn with the `graphics` words, and can say what a
press on it does. A **menu** goes on the bar along the window's top. A **dialog** is a
window over the window, which is there for as long as the description comes to it:

```bravo
use graphics

app "Dots"

record Dot
    x: number
    y: number
end

state
    colours: list of text = ["red", "green", "blue"]
    chosen: whole = 1
    dots: list of Dot = []
    seconds: whole = 0
    asking: truth = false
    name: text = "My dots"
end

function colour_of(which: whole) returns Colour
    when which
        is 1
            return red
        is 2
            return green
        else
            return blue
    end
end

window "{name}: {count(dots)} dots, {seconds} s" size 420 by 380
    menu "Picture"
        item "Clear" does
            clear(change dots)
        end
        item "Name it" does
            asking = true
        end
    end
    row
        pick colours into chosen
        label "Press the picture to put a dot there."
    end
    canvas 380 by 200
        background(white)
        ink(colour_of(chosen))
        for each d in dots
            circle(d.x, d.y, 5)
        end
    pressed x, y does
        add(change dots, Dot(x: x, y: y))
    end
    every 1 seconds does
        seconds = seconds + 1
    end
    if asking then
        dialog "A name for the picture"
            field "Name" into name
            button "Done" does
                asking = false
            end
        end
    end
end
```

Like a button, a menu's item, a clock and a press each have a `does`, and that's where the
state may change. To stop a clock, or take a dialog down, make the description stop
coming to it (`if running then every ... end`, `asking = false`). What a clock does can
ask which keys are down (`key("left")`), which is how something on a canvas is steered.

A **box to write in** is a `field` that says how many `lines` it shows: Enter starts a new
line in it, and the arrows go up and down. A **slider** is a knob on a line, which keeps
a number of the state between the two numbers it says (or a whole number, if that's what
the state has). A canvas can follow the pointer after a press: `dragged` is what's done
each time the pointer moves with the button still down, `released` when the button is let
go, and `scrolled` when the wheel turns over it. And an app can have **more windows**:
each one after the first says `when` it's shown, by a truth of the state. It comes when
that's made true, and closing it makes it false.

```bravo
use graphics

app "Sketch"

record Dot
    x: number
    y: number
    wide: number
end

state
    notes: text = ""
    thick: number = 3.0
    dots: list of Dot = []
    showing_help: truth = false
end

window "Sketch" size 520 by 460
    row
        slider "Pen" from 1 to 12 into thick
        button "Help" does
            showing_help = true
        end
    end
    canvas 480 by 220
        background(white)
        ink(blue)
        for each d in dots
            circle(d.x, d.y, d.wide)
        end
    pressed x, y does
        add(change dots, Dot(x: x, y: y, wide: thick))
    dragged x, y does
        add(change dots, Dot(x: x, y: y, wide: thick))
    end
    field "Notes" into notes lines 4
end

window "Help" size 300 by 150 when showing_help
    label "Hold the button down on the picture and move the pointer to draw."
    button "Thanks" does
        showing_help = false
    end
end
```

Each window is a window like any other on the desktop: it can be moved, made bigger, and
closed by its own button. Closing the first window closes the app.

An app can **draw all of itself**, as Theos's own Calculator does (it's written in Bravo).
`canvas fills` is a canvas as big as the window's inside, whatever the person makes that:
`paper_wide()` and `paper_tall()` say how big while it's drawn, `room_wide()` and
`room_tall()` anywhere else. `typed key does` says what a **key** does: `key` is the
letter or figure typed, or a key's name (`"enter"`, `"backspace"`, `"delete"`, `"esc"`,
`"tab"`, `"left"`, `"right"`, `"up"`, `"down"`, `"home"`, `"end"`, and `"ctrl+c"` with Ctrl
held). `round_box` draws buttons, `written_wide(words)` says how wide words are so they
can go in the middle, and `bold(true)` makes letters heavy.

```bravo
use graphics

app "Count keys"

state
    last: text = "nothing yet"
    presses: whole = 0
end

window "Count keys" size 320 by 200
    canvas fills
        background(white)
        ink(blue)
        round_box(20, 20, paper_wide() - 40, paper_tall() - 40, 16)
        ink(white)
        bold(true)
        letters(24)
        let words = "{last}: {presses}"
        write(words, (paper_wide() - written_wide(words)) / 2, paper_tall() / 2 - 12)
    end
    typed key does
        last = key
        presses = presses + 1
    end
end
```

An app that counts down can **ring** when it's done, as Theos's own Clock does (it's
written in Bravo too): `sound_alarm(words)`, from `use time`, shows Theos's alarm notice
with a chime. While it counts, `busy(true)` says the app is at work, so closing its window
only hides it and the alarm still comes; `busy(false)` when it's over.

```bravo
use time

app "Tea timer"

state
    left: whole = 0
end

window "Tea: {left} s" size 320 by 120
    row
        button "Three minutes" does
            left = 180
            busy(true)
        end
        button "Stop" does
            left = 0
            busy(false)
        end
    end
    if left > 0 then
        every 1 seconds does
            left = left - 1
            if left is 0 then
                busy(false)
                sound_alarm("The tea is ready")
            end
        end
    end
end
```

An app can let its user **speak instead of typing**, where the computer can take dictation
(`can_dictate()`, from `use sound`: it has a listening file and a second core). `dictate()`
switches it on: from then on what's said into the microphone is typed where the keys go, as
a keyboard would type it, so a `field` or a `typed key does` gets it with nothing more to
write. It stops with `stop_dictating()`, or by itself when nothing has been said for twenty
seconds; `dictating()` says whether it's on (to light a microphone button by). Theos's own
Pinch has such a button in its search line.

```bravo
use sound

app "Say it"

state
    words: text = ""
end

window "Say it" size 420 by 140
    field "What you say" into words
    if can_dictate() then
        button "Speak" does
            if dictating() then
                stop_dictating()
            else
                dictate()
            end
        end
    end
end
```

Run an app with Run in Bravo, from the Applications menu (the Menu button puts it there),
or with `launch` in the Terminal. Several programs can be open at once, each in a window
of its own (six windows between them, counting an app's other windows).

## A program in several files

`use "shapes"` brings in `shapes.bravo`, a file beside the program: its records, choices,
functions and `let`s become the program's. A used file can have a `main` of its own for
trying it out; a program that uses the file doesn't get it.

## Shaders

A shader is the small program a picture in three dimensions is coloured by: it's asked
once for every corner of every triangle, and once for every dot between them. In Theos a
shader is written in Bravo. It's a program with two functions: `corner`, which says where
a corner goes on the screen and what's carried from the corners to the dots between them,
and `colour`, which says what colour a dot is from what was carried to it.

```bravo
-- A shader: a thing coloured by how high each dot of it is, and lit from above.
use "space"

-- What it's set for a drawing.
record Given
    to_screen: Map
    low: number
    high: number
end

-- What a corner of the mesh brings, and what's carried from the corners to the dots.
record Corner
    place: Point
    facing: Point
end

record Carried
    height: number
    facing: Point
end

record Placed
    at: Screen
    carried: Carried
end

function corner(c: Corner, given: Given) returns Placed
    return Placed(
        at: placed(given.to_screen, c.place),
        carried: Carried(height: c.place.y, facing: c.facing),
    )
end

function colour(carried: Carried, given: Given) returns Dot
    let share = between((carried.height - given.low) / (given.high - given.low), 0.0, 1.0)
    let lit = 0.3 + 0.7 * max(unit(carried.facing).y, 0.0)
    return Dot(
        red: mixed(0.2, 1.0, share) * lit,
        green: mixed(0.5, 0.9, share) * lit,
        blue: mixed(0.2, 0.8, share) * lit,
        solid: 1.0,
    )
end
```

`use "space"` brings in Theos's own file of places, directions and maps (any program can
use it): `Point`, `Spot`, `Screen`, `Dot` and `Map`, with `plus`, `less`, `scaled`,
`along`, `crossed`, `length`, `unit`, `mapped`, `placed`, `moved`, `turned`, `mixed` and
`between`. `given` is what the shader is set for one drawing; `colour` may also take
`front`, the truth of whether the triangle faces the eye, and may give back `nothing` (it
then `returns maybe Dot`) for a dot that isn't drawn.

A shader is worked out for every dot, by the graphics chip where Theos has that chip's
driver and by the processor otherwise, so it's made into a plain row of sums when it's
made ready, and can only have what can be treated so: numbers, truths and records of
them; `if`; loops whose rounds are known (`repeat 5 times`, `for k from 1 to 8`); functions
that don't call themselves. No lists, texts or tables, no `while`, no `show`. A whole
number in a shader has to be known when the shader is made (a loop's count, which picture);
write `2.0`, not `2`, for a number. Its numbers are 32 bits long, as a chip's are, and a
number divided by nought is infinity where a program would stop.

With `use shade` a shader looks in the pictures it's handed: `red_at(picture, across,
down)`, `green_at`, `blue_at` and `solid_at` give what its `picture`-th picture (from 1)
has at a spot, across and down each from 0 to 1 (`picture_at(picture, spot)`, from
`space`, gives all four as a `Dot`).

Today Theos's own 3D core draws with shaders written this way (its lit shader is one);
a program of yours can write one and have it checked, and drawing with it from a program
is to come.

## When something is wrong

The checker reads the whole program before any of it runs, and says what's wrong in a
sentence with the line. A program that goes wrong while running (an item that isn't
there, a division by zero) stops with its line and a sentence. A program can't hurt the
computer: one that calls itself for ever, or keeps making things until it has taken 256
MB, is stopped the same way.

## A line at a time

When a program does something other than what was meant, go through it a line at a time
and look at what its names hold.

- **Step** (F10) starts the program and stops it before its first line. The line it has
  come to is marked in the text with a band and an arrowhead, and beside what the program
  has shown so far are its names, with what each holds now.
- **Step** again carries that line out and stops before the next. A function the line
  calls is carried out whole.
- **Step in** (F11) goes into the function the line calls, and stops before its first
  line. **How it got here** then lists the functions the program is in, the innermost
  first; a click on one shows that one's names, and goes to its line.
- **Step out** (Shift+F11) finishes the function it's in, and stops where that was
  called from.
- **Go on** (F5) lets it run: to its end, or to a marked line.
- A click in the margin beside a line (left of its number), or F9, **marks** the line: a
  red dot. With a line marked, **Run** runs as far as the first marked line the program
  comes to and stops there. A click on the dot takes the mark away. A mark put beside a
  line where nothing is done (`end`, a note, an empty line) goes to the next line where
  something is.
- While it's running between stops, **Step** stops it at the line it has got to: the way
  to find where a program that never ends is going round.

```bravo
function average(marks: list of whole) returns number
    var total = 0
    for each m in marks
        total = total + m
    end
    return total / count(marks)
end

function main()
    let marks = [7, 9, 4]
    show average(marks)
end
```

Mark the line `total = total + m` and press Run. The program stops there three times:
with `m` 7 and `total` 0, then 9 and 7, then 4 and 16. Each time, F5 takes it on.

A name shows once its line has been carried out, and only while the program is inside the
block it belongs to. A long list or text is cut short. In an app, a mark on a line inside
a button's `does` stops the app when the button is pressed, with what the app remembers
beside it.

A program gone through this way is made differently (none of it is machine code, none of
its work goes to the other cores), so it runs slower: from a little to about thirteen
times, in the programs it was measured on. Run with no line marked is as fast as ever.

## Every word

What every program has:

- `show value`: shows a value on a line of its own
- `ask(question)`: shows the question, waits, and gives what's typed as a text
- `count(x)`: how many items a list has, entries a table has, or letters a text has
- `bytes(list)`: a list of whole numbers as a `list of byte` (each has to be from 0 to 255)
- `int16s(list)`: a list of whole numbers as a `list of int16` (each from -32768 to 32767)
- `int32s(list)`: a list of whole numbers as a `list of int32` (each from -2147483648 to 2147483647)
- `add(change list, item)`: puts an item at the end of a list
- `insert(change list, place, item)`: puts an item in a list at a place
- `remove(change list, place)`: takes an item out of a list; `remove(change table, key)` an entry out of a table
- `clear(change x)`: empties a list or a table
- `contains(x, y)`: is the item in the list, or the words in the text?
- `find(x, y)`: where the item is in the list, or the words in the text (a maybe)
- `first(list)`: a list's first item (a maybe)
- `last(list)`: a list's last item (a maybe)
- `sort(change list)`: puts a list of numbers or texts in order
- `reverse(change list)`: turns a list back to front
- `keys(table)`: a table's keys, as a list
- `values(table)`: a table's values, as a list
- `has(table, key)`: is there an entry for the key?
- `join(list, between)`: a list of texts made one text
- `split(words, by)`: a text made a list of texts
- `upper(words)`: the text in capitals
- `lower(words)`: the text in small letters
- `trim(words)`: the text without spaces at its ends
- `part(words, from, to)`: the letters from one place to another
- `starts_with(words, start)`: does the text begin so?
- `ends_with(words, ending)`: does the text end so?
- `replace(words, old, new)`: the text with one thing put for another
- `text(x)`: anything as a text
- `whole(x)`: a text read as a whole number (a maybe)
- `number(x)`: a text read as a number (a maybe), or a whole number as a number
- `round(n)`: the nearest whole number
- `floor(n)`: the whole number below
- `ceiling(n)`: the whole number above
- `abs(n)`: without its minus sign
- `min(a, b)`: the smaller
- `max(a, b)`: the bigger
- `sqrt(n)`: the square root
- `power(n, p)`: n to the power p
- `sin(n)`, `cos(n)`, `tan(n)`, `atan2(y, x)`: angles, in radians; `pi`
- `asin(n)`, `acos(n)`: the angle whose sine, or cosine, is n (in radians; not a number if n is past 1 or -1)
- `random(low, high)`: a whole number from one to the other, at random
- `copy(words)`: puts a text where Copy puts things, to be pasted anywhere
- `copied()`: the text that Copy last kept

`use graphics`:

- `paper(wide, tall)`: a fresh white paper (640 by 400 if the program never asks)
- `paper_wide()`: how wide the paper is
- `paper_tall()`: how tall the paper is
- `room_wide()`: in an app, how wide a canvas that fills the window is now
- `room_tall()`: and how tall
- `background(colour)`: paints the whole paper
- `ink(colour)`: the colour of what's drawn next
- `pen(wide)`: how thick lines are
- `letters(tall)`: how tall written words are
- `bold(on)`: heavy letters (`bold(true)`), or plain ones again
- `written_wide(words)`: how wide the words would be, written now
- `round_box(x, y, wide, tall, corner)`: a filled box with rounded corners
- `colour(red, green, blue)`: a colour, each part from 0 to 255
- `black` `white` `grey` `red` `orange` `yellow` `green` `blue` `purple` `pink` `brown`: the colours that have names
- `dot(x, y)`: a dot
- `line(x1, y1, x2, y2)`: a line
- `box(x, y, wide, tall)`: a filled box
- `outline(x, y, wide, tall)`: a box's edge
- `circle(x, y, radius)`: a filled circle
- `ring(x, y, radius)`: a circle's edge
- `triangle(x1, y1, x2, y2, x3, y3)`: a filled triangle
- `write(words, x, y)`: words on the paper
- `picture(file, x, y)`: a picture from a file, its top left corner there, at its own size
- `picture_sized(file, x, y, wide, tall)`: the same, made that wide and tall
- `picture_wide(file)`: how wide the picture is, in dots (0 if there's no such picture)
- `picture_tall(file)`: how tall it is
- `picture_filling(file, x, y, wide, tall)`: the picture made to fill that box, its middle kept and what sticks out of the box left off; whether there was such a picture (it's kept small, so a program may show as many as it likes)
- `next_frame()`: shows the picture and waits for the next frame (a fiftieth of a second)
- `seconds()`: how long the program has been running
- `key(name)`: is the key down? `"left"`, `"right"`, `"up"`, `"down"`, `"space"`, `"enter"`, a letter or a digit
- `pointer_x()`: where the pointer is on the paper, across
- `pointer_y()`: where the pointer is on the paper, down
- `pointer_down()`: is the pointer's button held?

`use store`:

- `keep(name, value)`: keeps a value under a name
- `kept(name)`: what was kept under the name (a maybe)
- `forget(name)`: puts what was kept in the Recycle bin
- `write_file(name, words)`: writes a file of words in the program's folder
- `read_file(name)`: a file's words (a maybe)
- `file_names()`: the files in the program's folder
- `files_of(kind)`: the names of the files of a kind anywhere in Theos storage, the newest first: `"pictures"`, `"films"`, `"sounds"`, `"documents"`, `"pdfs"`
- `open_file(name)`: opens a file (in the program's folder, or anywhere in Theos storage) in the app that opens such files; whether there was such a file
- `pdf_words(file)`: the words on a PDF's pages, line by line with each line's place (a maybe: nothing if it can't be read as a PDF)

`use time`:

- `year()`, `month()`, `day()`: the date
- `weekday()`: the day's name
- `hour()`, `minute()`, `second()`: the time of day
- `uptime()`: how many seconds Theos has been running, exactly (it goes on with the program closed, and starts again with the computer)
- `wait(seconds)`: stands still that long
- `hours24()`: does the person's clock count the hours to 24?
- `sunrise()`, `sunset()`: when the sun rises and sets today, in minutes after midnight (maybes: nothing when no town is chosen in Settings, or it doesn't)
- `daylight()`: how many minutes the sun is up today (a maybe)
- `moon()`: what the moon is (`"Full moon"`); `moon_lit()`: how much of it is lit, from 0 to 100
- `sound_alarm(words)`: Theos rings, as for an alarm, even with the window hidden
- `busy(on)`: an app at work (`busy(true)`): closing its window only hides it
- `holiday_on(year, month, day)`: the holiday that day where the computer is (`""` for none)
- `moon_change_on(year, month, day)`: 0 a new moon, 1 a first quarter, 2 a full moon, 3 a last quarter, -1 none
- `sun_on(year, month, day)`, `moon_on(year, month, day)`: the sun and the moon that day in words

`use machine`:

- `bits_and(a, b)`, `bits_or(a, b)`, `bits_xor(a, b)`, `bits_not(a)`: a whole number's bits, bit by bit
- `shift_left(a, places)`, `shift_right(a, places)`: its bits moved up or down
- `low_bits(a, count)`: its lowest so many bits
- `count_ones(a)`: how many of its 64 bits are 1
- `first_one(a)`, `last_one(a)`: the place of its lowest and its highest bit that's 1, counted from 0 (64 and -1 when none is)
- `unsigned(bytes, place, count)`: bytes from a place as a whole number, lowest first
- `signed(bytes, place, count)`: the same where the top bit means minus
- `unsigned_big(bytes, place, count)`, `signed_big(bytes, place, count)`: highest first
- `float_at(bytes, place)`, `double_at(bytes, place)`: four or eight bytes as a number
- `text_at(bytes, place, count)`: bytes as a text
- `bytes_at(bytes, place, count)`: some of the bytes, as a list of their own
- `add64(a, b)`, `sub64(a, b)`, `mul64(a, b)`: sums of 64 bits without a sign, going round past the top
- `div64(a, b)`, `mod64(a, b)`, `below64(a, b)`: dividing and comparing as unsigned
- `shift_down(a, places)`: bits moved down, noughts coming in at the top
- `unsigned_text(a)`, `hex_text(a, digits)`: a number of 64 unsigned bits in figures, or in hex
- `bytes_of(n, count)`, `bytes_of_big(n, count)`: a whole number as bytes
- `bytes_of_text(words)`: a text as bytes
- `float_bytes(n)`, `double_bytes(n)`: a number as four or eight bytes
- `single(n)`: a number as four bytes can keep it (the nearest of those there is)
- `crc32c_over(bytes, place, count, sum)`, `crc32_over(bytes, place, count, sum)`, `crc16_over(bytes, place, count, sum)`: a checksum over bytes from a place, carried on from a running value
- `sha256_of(bytes)`: the SHA-256 of some bytes (32 bytes)
- `aes_locked(key, bytes)`, `aes_opened(key, bytes)`: every sixteen bytes locked or opened by AES (a key of 16, 24 or 32 bytes)
- `bytes_xor(a, b)`: two rows of as many bytes, joined byte by byte
- `read_bytes(file)`: a file's bytes (a maybe)
- `write_bytes(file, bytes)`: a file written from bytes
- `cores()`: how many processor cores the computer has
- `memory()`, `memory_free()`: its memory in bytes, and how much isn't in use
- `battery()`: how full the battery is, 0 to 100 (a maybe)

`use sound`:

- `note(name, seconds)`: a note by its name (`"C4"`, `"F#3"`, `"Bb5"`, `"rest"`), played after the notes before it
- `tone(hertz, seconds)`: the same by how many times a second it sounds
- `beep(hertz, seconds)`: a sound at once, over the tune
- `quiet()`: stops all sound
- `sounding()`: is anything still playing?
- `say(words)`: the words read aloud in Theos's voice
- `saying()`: is it still reading aloud? `stop_saying()`: stops it
- `can_dictate()`: can this computer take dictation?
- `dictate()`: what's said into the microphone is typed where the keys go, from now on
- `dictating()`: is dictation on? `stop_dictating()`: stops it

`use maths`:

- `exp(n)`, `ln(n)`, `log10(n)`: e to a power, and logarithms
- `atan(n)`, `sinh(n)`, `cosh(n)`, `tanh(n)`, `asinh(n)`, `acosh(n)`, `atanh(n)`: more angles, and the hyperbolic functions
- `erf(n)`, `erfc(n)`: the error function, and 1 less it
- `log_gamma(n)`: the logarithm of the gamma function (the factorial, one along)
- `rounded(n)`, `rounded_down(n)`, `rounded_up(n)`, `truncated(n)`: rounding that gives a number, however big
- `finite(n)`: is it a number (not infinity, not "not a number")?
- `divided(a, b)`: a divided by b, by nought too (infinity, where `/` stops the program)
- `decimals(n, places)`: the number written with so many figures after the point
- `sin32(n)`, `cos32(n)`, `ln32(n)`, `log10_32(n)`, `power32(a, b)`, `atan2_32(a, b)`: the same worked out in numbers of 32 bits

`use shade` (in a shader: "Shaders"):

- `red_at(picture, across, down)`, `green_at(picture, across, down)`, `blue_at(picture, across, down)`, `solid_at(picture, across, down)`: what a shader's picture has at a spot

`use nets` (the sums small networks are made of, on sheets: rows of numbers kept four bytes
each in a `list of byte`; Theos's own listening is written with them):

- `sheet_of(numbers)`, `numbers_of(sheet)`: a list of numbers as a sheet of one row, and a sheet's numbers
- `wider(halves)`: numbers stored two bytes each made four bytes each
- `spectra(sound, window, hop, lean)`: how much of each pitch is in a sound, every `hop` samples
- `across(sheet, rows, weights, rows_out, bias, stride)`: every column through a table of weights
- `along(sheet, rows, taps, each, stride)`: every row with taps of its own along it
- `ramped(sheet)`, `squashed(sheet)`, `logged(sheet, guard)`: nothing below nought; each number to between nought and one; each number's logarithm
- `summed(sheet, other)`: two sheets added
- `levelled(sheet, rows)`, `row_means(sheet, rows)`, `row_scaled(sheet, rows, by)`: each row brought level, each row's mean, each row times a number of its own
- `highest_rows(sheet, rows)`: for each column, the row with the biggest number
- `sound_row(sound)`: a sound's samples as a sheet of one row, from -1 to 1
- `unfolded(sheet, rows, taps, stride)`: stretches of every row laid side by side, for a table to go across
- `bent(sheet)`, `eased(sheet)`, `swished(sheet)`: each number put through a curve (its hyperbolic tangent; itself times how much of a bell curve lies below it; itself times itself squashed)
- `multiplied(sheet, other)`: two sheets multiplied
- `evened(sheet)`, `column_levelled(sheet, rows)`, `row_shifted(sheet, rows, by)`: the whole sheet brought level, each column brought level, each row plus a number of its own
- `turned(sheet, rows, per_head, rotary, theta, first)`: where each column stands turned into its numbers
- `attended(asking, keys, answers, rows, heads)`: every column of one sheet answered with a mix of another's columns, by how well it matches each
- `with_column(sheet, rows, column)`: a sheet with one more column at its end

`use firmware` (the kernel's own, for its part that runs the firmware's ACPI code; nothing
else is answered):

- `read_memory(address, bytes)`, `write_memory(address, bytes, value)`: the machine's memory
- `read_port(port, bytes)`, `write_port(port, bytes, value)`: I/O ports
- `read_pci(segment, bus, device, function, offset, bytes)`, `write_pci(..., value)`: PCI configuration space
- `read_region(space, address, bytes)`, `write_region(space, address, bytes, value)`, `region_problem()`: other address spaces (the embedded controller's)
- `nanoseconds()`, `stall(microseconds)`, `sleep(milliseconds)`: time
- `notify(device, value)`, `tell(words)`: a device's news, and words for the log
- `table_at(address, length)`, `find_table(signature, oem, oem_table)`: the firmware's tables

`use drive` (the kernel's own, for its parts that are a file system or read a partition table;
nothing else is answered):

- `read_drive(place, bytes)`: so many bytes of the volume from a place on, counted from 0 (nothing if they can't be read)
- `read_stretches(places)`: several stretches as one row of bytes, two numbers for each: a place (-1: noughts) and how many bytes
- `write_drive(place, bytes)`: those bytes put there, whether they could be (only while something is being added or changed)
- `write_data(place, from, bytes)`: so many bytes of the file that's being added put at a place, whether they could be
- `flush_drive()`: the drive told to finish everything it was given, whether it did

`use memory` (for Theos's own parts that stand alone, which hand out the computer's memory;
nothing else is answered):

- `word_at(address)`, `put_word(address, value)`: eight bytes of it, read and written as a whole number

`use data`:

- `sum(numbers)`: a list of numbers added up
- `mean(numbers)`: their average
- `median(numbers)`: the middle one
- `smallest(numbers)`: the smallest
- `largest(numbers)`: the largest
- `spread(numbers)`: how far they lie from their mean, as a rule
- `sorted(numbers)`: in order, as a new list
- `running(numbers)`: each added to all before it
- `tally(texts)`: how many there are of each, as a table
- `words_in(text)`: its words (runs of letters and figures, in any alphabet), as a list
- `alphabetic(text)`: is every letter of it a letter of some alphabet?

`use game` (things in a flat world; places are in dots, speeds in dots a second):

- `block(kind, x, y, wide, tall)`: a block, its middle at (x, y); gives a `Thing`
- `ball(kind, x, y, radius)`: a ball; gives a `Thing`
- `fixed(thing)`: it never moves
- `upright(thing)`: it never turns
- `ghost(thing)`: things pass through it; what touches it is still told
- `driven(thing)`: it goes as the program says, and pushes what it meets
- `paint(thing, colour)`: its colour
- `caption(thing, words)`: words on it
- `layer(thing, n)`: what's drawn over what (higher over lower)
- `hidden(thing, truth)`: not drawn, or drawn again
- `x_of(thing)`, `y_of(thing)`: where its middle is
- `angle_of(thing)`: how far it has turned, in degrees
- `speed_x(thing)`, `speed_y(thing)`: how fast it's going
- `put(thing, x, y)`: puts it somewhere at once
- `turn(thing, degrees)`: turns it to an angle at once
- `go(thing, x, y)`: the speed it goes at from now
- `push(thing, x, y)`: speed added to what it has
- `spin(thing, degrees)`: how fast it turns, degrees a second
- `bouncy(thing, amount)`: 0 doesn't bounce, 1 keeps all its speed
- `grip(thing, amount)`: 0 is ice, 1 is rubber
- `heavy(thing, times)`: how many times as heavy as usual for its size
- `gravity(x, y)`: which way things fall and how fast they gather speed (0, 600 to begin with)
- `advance()`: the world a fiftieth of a second later
- `draw()`: the world onto the paper
- `look_at(x, y)`: that place of the world in the paper's middle
- `follow(thing)`: the thing kept in the paper's middle
- `touching(thing, kind)`: the things of a kind it met in the last `advance`, as a list
- `touches(thing, other)`: did the two meet?
- `on_ground(thing)`: is something solid under it?
- `bump(thing)`: how fast its hardest meeting was
- `things(kind)`: every thing of a kind, as a list
- `thing_at(x, y)`: the thing at a place (a maybe)
- `kind_of(thing)`: its kind
- `there(thing)`: is it still in the world?
- `take_away(thing)`: takes it out of the world
- `hinge(thing, other, x, y)`: joins two things at a point; each turns about it
- `pin(thing, x, y)`: pins a thing to the world at a point, to turn about it
- `rod(thing, other)`: keeps two things as far apart as they are
- `rope(thing, other, length)`: keeps two things no further apart than that
- `hang(thing, x, y)`: hangs a thing from a point by a rope
- `let_go(thing)`: lets go of everything a thing is joined to
- `colour_of(thing)`: its colour
- `caption_of(thing)`: the words on it
- `wide_of(thing)`: how wide it is
- `tall_of(thing)`: how tall it is
- `scene()`: the whole world as words
- `load_scene(words)`: those words made the world
- `picture_for(thing, file)`: a picture shown on the thing, sized and turned with it
- `picture_of(thing)`: the name of the picture on it (no name: none)
- `everything()`: every thing there is
- `resize(thing, wide, tall)`: makes it another size (a ball: as wide across)
- `rename(thing, kind)`: says anew what kind of thing it is
- `freed(thing)`: it's no longer fixed or driven
- `keep_upright(thing, on)`: whether it stays upright
- `pass_through(thing, on)`: whether other things pass through it
- `moves_of(thing)`: "free", "fixed" or "driven"
- `shape_of(thing)`: "block" or "ball"
- `is_upright(thing)`, `is_ghost(thing)`, `is_hidden(thing)`: how it was set
- `bouncy_of(thing)`, `grip_of(thing)`, `heavy_of(thing)`, `layer_of(thing)`: and those

`use game3d` (the same in space: x across, y away, z up):

- `block(kind, x, y, z, wide, deep, tall)` and `ball(kind, x, y, z, radius)` in space
- `z_of(thing)`, `speed_z(thing)`: its height, and how fast it rises
- `put(thing, x, y, z)`, `go(thing, x, y, z)`, `push(thing, x, y, z)`, `gravity(x, y, z)`: as in a flat world, with depth
- `eye(x, y, z)`: where the world is seen from
- `look_at(x, y, z)`: what the eye looks at
- the rest as in a flat world: `fixed`, `upright`, `ghost`, `driven`, `paint`, `hidden`, `x_of`, `y_of`, `angle_of`, `speed_x`, `speed_y`, `turn`, `spin`, `bouncy`, `grip`, `heavy`, `advance`, `draw`, `follow`, `touching`, `touches`, `on_ground`, `bump`, `things`, `kind_of`, `there`, `take_away`, `scene`, `load_scene`

In an app's window:

- `column`: what's inside, one under another, down to its `end`
- `row`: what's inside, side by side, down to its `end`
- `label words`: words
- `button words does`: a button, and under it what pressing it does, down to its `end`
- `field words into name`: a line to type on; `name` is a text in the state
- `field words into name lines 8`: a box of so many lines to write in (Enter starts a new line)
- `slider words from 0 to 10 into name`: a knob to slide between two numbers; `name` is a number in the state, or a whole number
- `tick words into name`: a box to tick; `name` is a truth in the state
- `space`: a little room
- `pick words into name`: a list of words to pick one of; `name` is a whole number in the state (which one, from 1; 0 for none)
- `every 2 seconds does`: something done by the clock, down to its `end`
- `canvas 300 by 200`: a picture, drawn by the lines under it with the `graphics` words, down to its `end`
- `canvas fills`: a canvas as big as the window has room for, drawn again when that changes
- `typed key does`: what a key pressed in the window does, down to its `end`; `key` is the letter typed or the key's name
- `pressed x, y does`: before a canvas's `end`: what a press on it does, and where it was
- `dragged x, y does`: after that: what's done as the pointer moves with the button still down
- `released x, y does`: and when the button is let go
- `scrolled x, y, steps does`: last: what turning the wheel over the canvas does; `steps` is how far, more than none down the page
- `closing does`: what's done as the window is closed, before the app ends (what it has to keep, kept)
- `opened place does`: what's done when Theos opens the app at one of its things (from the Applications menu's search); `place` is its place in the app's list, from 1
- `window title when name`: another window of the app's (after its first), shown while `name`, a truth in the state, is true; closing it makes that false
- `menu name`: a menu on the window's bar, down to its `end`, with an `item words does` ... `end` for each thing in it
- `dialog title`: a window over the window, with what's in it, down to its `end`
