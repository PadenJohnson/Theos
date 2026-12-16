# Games made on Theos: the layers under a game studio

*Begun 14 December 2026. What's built is said as built; the rest is the plan.*

Theos has games of its own, written in Rust with the rest of it. This is about the other
kind: games people make **on** Theos. The aim is a game studio, an app where things are put
in a scene by hand, given their behaviour in Bravo, and played. A studio is the top of a
stack, and it's only as good as what's under it, so the layers come first:

| Layer | What it is | Where | Today |
|---|---|---|---|
| The mathematics core | Solid bodies that fall, slide, roll, stack and bounce, in a plane and in space; and the rest games lean on (easing, random numbers, neighbours found quickly) | `src/math` (`rigid`, `rigid3`, `contact`, `laws`, `motion`, `rand`, `grid`) | built, and checked by `tools/mathtest` |
| The graphics engine | A paper for flat pictures, cut safely to its edges; and the 3D core with its stage (a lamp, shadows, smooth edges, on every core) | `apps/docs/src/paper.rs`; `src/g3d` | built; both now draw a game's world |
| **The game layer** | A world of things: each a body from the mathematics core, with what a game wants to know besides. Flat, and in space. Written as words and read back (a scene) | `src/game` | **new** |
| **Bravo's game sub-languages** | `use game` (a flat world) and `use game3d` (a world in space): the same words, with depth | `src/bravo/kit.rs`, `play.rs` | **new** |
| The studio | An app: scenes laid out by hand, behaviour in Bravo, Play | to come | not begun |

## The game layer (`src/game`)

A game's world is a list of **things**. A thing is one of the mathematics core's bodies (so
it falls and collides as things do, with no code of the game's) plus:

- its **kind**, a word of the game's own ("coin", "wall"), which is how a game asks about
  things ("what coins is the player touching?");
- how it **behaves**: free (as things are), *fixed* (the ground), *upright* (it never
  turns: a figure on its feet), a *ghost* (other things pass through it, and what touches
  it is still told: a coin, a doorway), or *driven* (it goes as the game says and no other
  way, pushing what it meets: a lift);
- how it **looks**: a block or a ball, a colour, words on it, its layer.

Each frame the game calls `advance`, which moves the world on a fiftieth of a second and
works out what met what. Then it asks: `touching`, `touches`, `on_ground`, `bump` (how hard
the hardest meeting was, for a sound), `things` of a kind, the `thing_at` a place.

The layer draws nothing itself. It says what there is to draw and where (`World::draws`,
`Space::draws`), and whoever shows the game draws that: Bravo's paper for a flat world, the
3D stage for one in space, a list of lines in `tools/bravotest`. That's what lets the same
world be checked without a screen, shown in Bravo's editor, and, later, shown in a
studio's own view with handles drawn round what's chosen.

Like Bravo and the mathematics core it uses nothing of the kernel, so one copy of the code
runs in Theos's apps and in the tools that check it.

### A scene is words

The whole of a world can be written out and read back:

```
scene 1
gravity 0 600
look 240 150
block "floor" 240 290 480 20 fixed
block "hero" 100 200 20 40 upright colour 2b6fe0 caption "A \"hero\"" layer 2
block "lift" 300 250 80 10 driven speed 0 -40
ball "coin" 150.5 180 8 ghost colour f5d327
```

A line a thing: its kind, where its middle is, its size, then whatever about it isn't the
usual, each by its word. A world in space is the same with one more number for each place
and size, and begins `space 1`. This is the file a studio will save and a game will load
(`load_scene(read_file("level one.scene") or else "")`), and because it's plain text a
person can read it, change it by hand, and see what changed between two versions of a
level. A word the reader doesn't know stops the reading and says which line, so a scene
from a newer Theos is never half read; and a scene that can't be read leaves the world as
it was.

### What was decided, and why

- **The physics is the mathematics core's, not a simpler one made for games.** A second,
  "arcade" way of moving things would have been quicker to write and would have had to be
  explained beside the first for ever. One way: things are solid bodies. What games need
  that solid bodies don't give by themselves is said as a property of a thing (*upright*,
  *driven*, *ghost*) and done with what the core already has (no moment of inertia; a
  kinematic body; a sensor).
- **Nothing sleeps.** The core puts resting bodies to sleep and stops reporting their
  contacts. A game asks "is the player on the ground?" every frame, of a player that may
  have stood still for a second, so in a game's world nothing sleeps. It costs time in
  worlds with hundreds of resting things; if that matters, sleeping can come back with the
  contacts remembered.
- **Pairs the physics doesn't look at are looked at by the layer.** The core only tests
  pairs of which forces can move at least one. A cart the game drives over a coin that's a
  ghost is neither; the layer tests those pairs itself (`rigid::touching`,
  `rigid3::touching`), so "touching" means the same whatever the two things are.
- **A thing is a number that's never used twice.** A game holds on to things (in
  variables, lists, records), and one of them may be taken away while it's still held.
  Asking about such a thing stops the game with a sentence; it never quietly answers about
  some other thing that got the same place.
- **Lengths are dots, times seconds, angles degrees**, y down in a flat world (as on the
  paper), z up in space. Fifty dots are taken to be a metre where the physics needs to
  know what's near and what's slow.

## Bravo's side

`use game` and `use game3d` are the layer's functions by plainer names; what each word is,
is in [language.md](language.md) and, for people writing games, in
[bravo-guide.md](bravo-guide.md) (the same text Bravo's Help shows). A thing is a value of
type `Thing`: it can be named, handed to functions, kept in lists and records and compared
with `is`, and nothing else; the checker knows it isn't a number.

A game in Bravo is a loop of its own:

```
while true
    -- what the keys say
    advance()
    -- what happened: touching, on_ground ...
    background(sky)
    draw()
    -- the score, written over the world
    next_frame()
end
```

`draw()` puts the world on the paper where the loop says, so a game paints what it likes
under it and over it with the `graphics` words it already knows.

A game with more than one thing going on needn't weave them into that one loop. Each can
be a function with a loop of its own, started `together` ([language.md](language.md),
"Several things at once"):

```
together
    play(hero)        -- the loop above
    lift(platform)    -- go(platform, 0, -40); wait(2); go(platform, 0, 40); wait(2); for ever
    tune()            -- notes, one after another
end
```

They share the world, which is how the lift's moving shows in what `play` draws.

## What a studio needs, and whether it's there

| A studio does this | It needs | There? |
|---|---|---|
| Shows the scene and lets things be picked and dragged | what there is to draw, and the thing at a place | yes (`draws`, `thing_at`); for space, picking through the eye isn't made |
| Changes a thing's properties in a panel | every property readable and settable, one at a time | yes: `resize`, `rename`, `freed`, `keep_upright`, `pass_through` set what couldn't be set, and `moves_of`, `shape_of`, `is_upright`, `is_ghost`, `is_hidden`, `bouncy_of`, `grip_of`, `heavy_of`, `layer_of` read back what couldn't be read (16 December 2026) |
| Saves a level and opens it again | scenes as words | yes |
| Plays the level | the same world run by the same code | yes: a studio and a game share `src/game` |
| Gives things behaviour | Bravo run against the world | yes, as a program with its own loop, and (new) as several loops at once: `together` starts a function for the world and one for each thing that does something by itself (a lift, a guard), which take turns at `wait` and `next_frame`. A behaviour for *every thing of a kind* ("every coin spins") wants a task started for each of a list of things, which `together` can't say yet (its lines are written out) |
| Pictures for things | sprites: a picture file shown on a thing, turned and sized with it | yes, in a flat world (16 December 2026): `picture_for(thing, file)`, and a scene keeps it (`picture "hero.png"`). The picture is any in the program's folder or in Theos storage, by its name. Not in space yet |
| Sounds on events | `use sound` beside `use game` | yes (`bump` says how hard) |
| Things joined together | hinges, ropes | yes, in a flat world (new): `hinge`, `pin`, `rod`, `rope`, `hang`, `let_go`; a scene keeps them (`hinge 2 3 200 200`, by the things' places among its lines). Not in space yet |
| Ground made of tiles | a grid of blocks drawn and collided as one | **no** (many fixed blocks work, slowly) |
| Shapes other than blocks and balls | the core's polygons, capsules and hulls | the core has them; the layer doesn't yet |

## Order of work

1. **Done:** the game layer, flat and in space, with scenes; Bravo's `game` and `game3d`;
   drawn in Bravo's editor and a program's own window; checked by `tools/bravotest`.
2. Pictures for things. **Done** in a flat world (a thing's picture, sized and turned
   with it). Still to do: a picture on a block's faces in space.
3. More of the core brought up. **Done:** joints in a flat world. Still to do: polygons and
   capsules, a pointer that picks things up (the core's `hand`), picking through the eye
   in space, joints in space.
4. Behaviour that belongs to a kind of thing, so a scene's things can be given their
   Bravo in a studio (tasks, new, are what it will run on: a task for each thing that
   does something by itself).
5. The studio itself. **Done, a first version** (16 December 2026): the Game Studio, in
   the Applications menu under More. It's written in Bravo (`apps/bravo/studio.bravo`, 351
   lines), on this layer through `use game`, which is the proof that the layer and the
   language carry a tool of this kind. It shows the level; a thing is chosen with a press
   and moved by holding it; its panel sets its kind, size, turn, whether it stays put,
   stands upright or lets things through, how bouncy it is, its colour, words and
   picture; Block and Ball add things, Delete takes one away; Play lets the level go and
   Stop puts it back; a level is saved as a `.scene` file in the app's own folder and
   opened again. Still to do in it: sizing and turning a thing by its corners, joints,
   copying a thing, a grid to snap to, Undo, zooming, and things' behaviour (4).
6. Speed: Bravo compiled ([language.md](language.md)), since a game's own loop is where
   an interpreter is slowest. Begun: a program is carried out as instructions now, which
   machine code is to be made from.

Tried so far only in the test machine (QEMU), like the rest of Bravo; not on a real
computer.
