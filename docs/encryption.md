# Locking things: encryption on Theos

*Started 2026-12-15. Source: [`src/lock.rs`](../src/lock.rs) (the locked file),
[`src/math/chacha.rs`](../src/math/chacha.rs), [`blake2.rs`](../src/math/blake2.rs),
[`argon2.rs`](../src/math/argon2.rs) (what it stands on),
[`src/math/strongrand.rs`](../src/math/strongrand.rs) and [`src/random.rs`](../src/random.rs)
(the random numbers keys are drawn from); tests: [`tools/theoslock`](../tools/theoslock)
(which is also how a locked file is opened on another computer) and
[`tools/mathtest`](../tools/mathtest).*

## What was asked for

Encryption for Theos that's fast and that people can take as much or as little of as they
like: mainly locked files, but also locked folders, a person's own things, a partition,
or the whole drive. With what's coming in mind (computers that could break today's
public-key ciphers). And then, decided on 15 December 2026:

- **Every part is optional.** Nothing is locked unless someone locks it.
- **The person chooses**: what's locked, how hard a passphrase is to try, and what else
  (if anything) opens it.
- **The computer's security chip (TPM) should be usable** where there is one. Not needed.
- **By default there is no key that restores everything.** A file locked with a
  passphrase opens with that passphrase and with nothing else, for anyone: not for Theos,
  not for whoever made Theos. A second way in exists only if the person adds one.

That last one has a price, and Theos says so wherever something is locked: **a forgotten
passphrase means the file stays locked for good.**

## What's there today

| | |
|---|---|
| **Locked files** | Files, in Theos storage: *Lock* on a file or a folder asks for a passphrase (twice) and how hard it should be to try, writes `Name.locked` beside it, reads it back from the drive and opens it with the passphrase that was typed, and only then deletes what it was made from (for good: not to the Recycle bin, where it would lie unlocked), along with the small pictures Photos and Videos kept of it so as to open quickly. *Unlock* (or opening a locked file) asks for the passphrase and puts the file back under its own name, whatever the locked file has been renamed to; nothing appears under that name unless every piece opened, and a wrong passphrase is simply asked for again. The locked file then goes to the Recycle bin, still locked. A folder is locked as one file (packed in memory first, so it has to fit there) and comes back as the folder it was. A locked file on a USB drive is copied to Theos first. |
| **The vault** | Files' vault keeps things in less room (each stretch that's the same kept once, what packs packed) and, once **Lock vault** is pressed, under a passphrase: the vault gets a key of its own, kept in `Vault/Key.locked` (a locked file like any other, so its passphrase works as a locked file's does and `tools/theoslock` opens it), and every piece is sealed with XChaCha20-Poly1305 under that key (its id, a BLAKE2b hash keyed with it, in what the seal covers), the catalog of names too. It's opened once with the passphrase and closed when the computer sleeps; things are taken out to be opened. [development.md](development.md#the-vault-kept-once-packed-locked-if-wanted-2026-12-19-evening) has the layout. |
| **Off Theos** | `tools/theoslock` opens and makes the same files on any computer Rust builds on, with the same code. Nothing locked on Theos needs Theos to be read again. |
| **Random numbers nobody can guess** | Keys, salts and nonces are drawn from a generator fed by the processor's own generator (where it has one), a Raspberry Pi's, and always the time work takes. Wi-Fi's and Bluetooth's random numbers come from it now as well (they used to come from the clock). |

Not there yet, in the order planned: folders that stay folders while they're locked and
open in place; a person's whole space locked with their passphrase; Theos's storage
partition; the whole drive, asked for by the loader; a key kept by the computer's
security chip; a file locked for another person (which is where the post-quantum part
comes in). See "The plan" below.

## How it's put together

**One key for each thing, and ways in to that key.** A locked file has a key of its own,
256 bits drawn at random, which is what its bytes are locked with. The key is kept in the
file, itself locked, once for each *way in*: by a key made from a passphrase, or by
another key held somewhere (a locked folder's, a file on a USB stick, later one the
security chip keeps). So changing a passphrase, or adding a second way in, rewrites a
few hundred bytes of ways-in and never needs the old passphrase to be remembered by
anything; and the same arrangement works unchanged for a file, a folder, a person's
things and a drive. The only choice that differs between them is how much is locked.

**The cipher: XChaCha20-Poly1305.** Bytes are locked with ChaCha20 and sealed with
Poly1305 (RFC 8439), with XChaCha20's long nonce. It was chosen because:

- it's quick on everything Theos runs on, with nothing asked of the processor but
  sums, turns and exclusive-ors: a Raspberry Pi 4 has no AES instructions, and AES
  without them is both slow and hard to write so that its timing gives nothing away;
- it takes the same time whatever the key and the bytes are;
- every piece carries a tag, so a locked file that's been changed, cut short, or had
  pieces moved doesn't open at all, and Theos never shows bytes it can't vouch for;
- a 256-bit key of this kind is not what a quantum computer threatens. (Grover's search
  halves the strength of a symmetric key at most, and 128 bits' worth is still beyond
  reach. What such computers break is public-key cryptography, which locked files don't
  use at all.)

ChaCha20 is done four blocks at a time in the processor's vector registers (NEON on a
Raspberry Pi, SSE2 on a PC), Poly1305 on 64-bit numbers two blocks at a time, and a
file's pieces, none of which depends on another, are shared among the cores. Measured
on a Raspberry Pi 4: the cipher alone 189 MB/s on one core (`tools/mathtest`); a file
locked at 420 MB/s and unlocked at 434 MB/s on its four cores, in memory (`theoslock
speed`; 147 and 150 MB/s on one). On Theos itself in the test machine on the same Pi, in
the build used for testing, which has its checks left in: 185 and 148 MB/s on four
cores, 91 and 81 on one. Theos asks the cipher for the standards' own answers at every
start, as it does AES, and locks nothing if they aren't given.

**The passphrase: Argon2id.** A key is made from a passphrase by Argon2id (RFC 9106),
which is slow and needs a lot of memory on purpose: whoever tries passphrases by the
million has to pay that for every try. How much is the person's to choose when locking:

| | memory | times through | a try on a Raspberry Pi 4 |
|---|---|---|---|
| Quick | 19 MiB | 2 | 0.09 s |
| Standard | 64 MiB | 3 | 0.5 s |
| Strong | 256 MiB | 4 | 2.7 s |

(As `tools/mathtest` measures them. On Theos itself, in the test machine on the same Pi
and in the build used for testing, which has its checks left in: 0.17 s, 0.8 s and
4.1 s. Locking a file costs that twice, since it's opened again to check it, and
unlocking once.)

The cost is written in the file beside the way in, so a file locked on a big computer
still opens on a small one that has the memory, and costs the same to attack anywhere.

**No ciphers stacked on ciphers.** One well-studied cipher with a 256-bit key, used
correctly, is the whole of it. Running two over each other buys nothing against the
attacks that actually happen (a guessed passphrase, a stolen unlocked computer) and
doubles the places to go wrong.

**Where post-quantum cryptography comes in.** Only where there's a public key: locking a
file *for someone else* so that they can open it and you needn't share a passphrase, and
checking that an update really is Theos. For those the plan is to use two schemes
together, an established one and a post-quantum one (X25519 with ML-KEM-768 for locking
to a person; Ed25519 with ML-DSA-65 for signatures), so that what's locked stays locked
unless *both* are broken. None of that is built yet.

## The locked file

Everything is a whole number of bytes; numbers are low byte first.

```text
"THEOSLOCK" 0          ten bytes that say what this is
version                1
cipher                 1: XChaCha20-Poly1305
chunk                  how big a piece is, as a power of two (16: 64 KiB)
slots                  how many ways in there are (1 to 16)
file id                sixteen bytes drawn at random
nonce                  nineteen bytes drawn at random (each piece's begins with them)
each slot:
    kind               1: a passphrase; 2: a key handed over as it is
    length             two bytes: how many bytes of this slot follow
    label              a byte of length, then that many of words ("passphrase", "Ann")
    (a passphrase:)    memory in KiB (4), passes (4), lanes (1), salt (16)
    nonce              twenty-four bytes
    wrapped            the file's key locked with the slot's: 32 + 16 bytes
about                  two bytes of length, then that many and a sixteen-byte tag:
                       the file's own name and date and what it is, locked
pieces                 each `chunk` bytes (the last, what's left), locked, with its
                       sixteen-byte tag
```

- **A slot's key**, for a passphrase: Argon2id of the passphrase's bytes (UTF-8, as
  typed) with the slot's salt and cost, 32 bytes out, and `Theos lock 1` as Argon2's
  associated data. For a key: the 32 bytes themselves.
- **A slot's tag** covers the first thirteen bytes of the file, the file id, and the
  slot up to its nonce. So a slot can't be moved to another file.
- **A piece's nonce** is the file's nineteen bytes, the piece's number (four bytes, high
  byte first), and a last byte: 1 for the file's last piece, 0 for the others. **A piece's
  tag** covers the BLAKE2b-256 hash of `Theos lock 1 header` followed by the header up
  to the end of its slots. So pieces can't be reordered, dropped from the end, or moved
  to another file, and a header that's been changed opens nothing.
- **The notes** (`about`) are locked like a piece, numbered 4,294,967,295 with a last byte
  of 2. Each note is a byte saying what it is, two of length, and itself: 1 the file's
  name, 2 its date (as FAT packs one), 3 what the file holds (0 a file, 1 a locked
  folder's key, 2 a folder packed as a ZIP). Notes a Theos doesn't know are stepped over.
- **A kind of slot a Theos doesn't know** (one added later) is stepped over too, since
  every slot says how long it is: the file still opens by a kind it does know.
- A header is never more than 32 KiB, and can't ask for more than 1 GiB or 64 passes of
  passphrase work: a file that's been meddled with mustn't be able to keep a computer
  busy for a week.

Pieces are locked and unlocked one at a time, so a file never has to fit in memory and
any part of a locked file can be read without the rest.

**Changing the ways in.** Whoever can open a file can add a way in, or take one away
(the passphrase changed). The file's own key stays; every piece is locked again under a
fresh nonce, because each piece's tag covers the header. Taking a way in away keeps out
whoever only knew that way in. It can't keep out someone who opened the file while they
could and kept a copy: for that, lock it afresh.

## Random numbers nobody can guess

A key is only as good as the random numbers it was drawn from, and before this Theos
had none of that kind: its random numbers were for games (`math::rand`, seeded from the
clock), and anyone who knew roughly when the computer started could have worked them
out.

- **The pool** (`strongrand::Pool`): everything unpredictable that's gathered, hashed
  together with BLAKE2b, with a careful count of how many bits of it nobody could have
  guessed.
- **The generator** (`strongrand::Generator`): ChaCha20 under a key drawn from the pool.
  Each draw first replaces the key with part of what the cipher gave and only then hands
  over the rest, so what was handed over can't be worked back to from the generator's
  memory afterwards. Nothing is given until the pool has had 256 bits; after that the
  key is renewed from the pool every minute in use and every megabyte.
- **What's gathered:**
  - the processor's own generator: RDSEED or RDRAND on PCs (Intel from 2012, AMD from
    2015), RNDR on the newest ARM cores. What it gives is looked over first, because
    some have answered with all ones when broken;
  - a Raspberry Pi 4's or 5's generator (written from Linux's driver; *waiting for a try*
    on a real Pi, and counted as nothing until then);
  - **the time work takes**, always, whatever else there is: the processor's cycle
    counter read after a little work that walks through memory. The last few counts
    differ every time, because of everything else the processor and its memory are
    doing. Each reading is tested before it counts (a clock that stands still, or
    steps evenly, counts for nothing) and four are asked for every bit claimed, after
    Stephan Müller's "CPU Time Jitter" generator and the tests of NIST SP 800-90B. On a
    Raspberry Pi 4, 256 bits take 2 ms;
  - when things happen (keys, the pointer), mixed in and counted as nothing.

  So no one source has to be trusted: a processor whose generator were weak would still
  leave the timing, and the other way about.

`selftest=random` on the boot line draws some and says in the log where this computer's
come from. On a real PC (a Dell Latitude E6530, 15 December 2026) the log read: `random:
ready (from the processor's generator (RDRAND), the time work takes; 1024 timings
counted, 4 not; the cipher gave the standards' answers)`. Locking a file hasn't been
tried on a real computer yet.

## What it doesn't do

Plainly, so nobody relies on what isn't there:

- **A forgotten passphrase can't be got round.** That's the point, and the default. A
  second way in has to be added while the file can still be opened.
- **A short or guessable passphrase is the weak part**, always. Argon2id makes each
  guess cost a second or so and tens of megabytes; that's a great deal against four
  random words and very little against `1234`.
- **A locked file's size shows, and so does the name it's been given.** (Its own name
  and date are inside, locked; `Letter.txt.locked` renamed to `x.locked` gives nothing
  away but its length.) The date is kept but not yet put back: an unlocked file is dated
  the day it was unlocked.
- **Quick, not yet as quick as it can be.** Poly1305 is the slower half now and isn't in
  the vector registers yet, and a PC with AVX2 could do ChaCha20 eight blocks at a time.
- **What it was made from may linger on the drive.** Theos deletes the original once the
  locked file has been checked, but a deleted file's bytes stay on a drive until
  something is written over them, and on USB sticks and SSDs even writing over them
  can't be relied on. Locking the whole partition or drive, which is still to come, is
  the answer to that; until then, something that must never be readable from the drive
  shouldn't be put on it unlocked first.
- **Its name may still be in Theos's own lists.** The small pictures Photos and Videos
  keep are taken out when a file is locked, and so are an edited photo's kept originals;
  the list of what was open lately still has the name it had.
- **While a file is unlocked, it's unlocked.** Locking protects what's on a drive that's
  lost, lent or thrown away. It doesn't protect against someone at the computer while
  the file is open.
- **It doesn't yet protect against Theos itself being changed** on the stick by someone
  who has it in their hands and gives it back. (Secure Boot checks the loader and the
  loader checks Theos's kernel; a locked drive asked for by the loader is in the plan.)

## The plan

1. ~~The ciphers, the passphrase work, the locked file, random numbers~~ (done).
2. ~~Lock and Unlock in Files; the tool for other computers~~ (done).
3. **Locked folders that stay folders**: each file inside locked by itself under the
   folder's key, so the folder is opened once with its passphrase and then used like any
   other (files of any size, opened in place, nothing unlocked onto the drive), and
   closed again by a button, by sleep, or by turning the computer off. Names hidden if
   wanted. (Partly there in the locked vault, 2026-12-19: opened once, closed by a button
   or by sleep, names hidden; what's still to come is opening a file in place, without
   taking it out.)
4. **A person's own things**, locked the same way under the passphrase they sign in with.
5. **Theos's storage partition**, whole (a cipher made for drives: AES-256-XTS where the
   processor has AES, Adiantum where it hasn't).
6. **The whole drive**, with the passphrase asked for by Theos's own loader.
7. **The computer's security chip (TPM)** as a way in: a key the chip only gives up on
   this computer, with a short PIN that the chip itself stops anyone guessing at. That's
   what makes a PIN safe; without a chip, a PIN can't protect anything, because nothing
   stops every PIN being tried.
8. **A recovery code**, for whoever asks for one: a second way in, printed or written
   down. Never made unless asked for.
9. **A file locked for someone else**, and checked updates: the public-key part, an
   established scheme and a post-quantum one together.

Each stays optional, and each is its own choice.
