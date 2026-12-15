#!/usr/bin/env python3
"""A Theos locked file opened by code that isn't Theos's: Python's `cryptography` for
ChaCha20-Poly1305, hashlib for BLAKE2b, and OpenSSL (3.2 or later) for Argon2id, following
docs/encryption.md and nothing else. If this and src/lock.rs agree, the page says what the
code does, and a locked file doesn't need Theos's code to be read.

    other.py FILE.locked PASSPHRASE [OUT]      (or --key HEX in place of the passphrase)

Prints the notes kept with the file and writes it to OUT (or says how long it is).
"""
import hashlib
import struct
import subprocess
import sys

from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305


def hchacha20(key, nonce16):
    """A key for one use from a key and sixteen bytes (the XChaCha20 draft, 2.2)."""
    s = list(struct.unpack("<4I", b"expand 32-byte k")) + list(struct.unpack("<8I", key)) + list(struct.unpack("<4I", nonce16))
    rotl = lambda v, n: ((v << n) & 0xFFFFFFFF) | (v >> (32 - n))

    def quarter(a, b, c, d):
        s[a] = (s[a] + s[b]) & 0xFFFFFFFF; s[d] = rotl(s[d] ^ s[a], 16)
        s[c] = (s[c] + s[d]) & 0xFFFFFFFF; s[b] = rotl(s[b] ^ s[c], 12)
        s[a] = (s[a] + s[b]) & 0xFFFFFFFF; s[d] = rotl(s[d] ^ s[a], 8)
        s[c] = (s[c] + s[d]) & 0xFFFFFFFF; s[b] = rotl(s[b] ^ s[c], 7)

    for _ in range(10):
        quarter(0, 4, 8, 12); quarter(1, 5, 9, 13); quarter(2, 6, 10, 14); quarter(3, 7, 11, 15)
        quarter(0, 5, 10, 15); quarter(1, 6, 11, 12); quarter(2, 7, 8, 13); quarter(3, 4, 9, 14)
    return struct.pack("<8I", *(s[0:4] + s[12:16]))


def xopen(key, nonce24, covered, sealed):
    """XChaCha20-Poly1305: bytes and their tag unlocked, or None."""
    try:
        return ChaCha20Poly1305(hchacha20(key, nonce24[:16])).decrypt(b"\0\0\0\0" + nonce24[16:], sealed, covered)
    except Exception:
        return None


def argon2id(words, salt, memory, passes, lanes):
    out = subprocess.run(
        ["openssl", "kdf", "-keylen", "32", "-binary", "-kdfopt", "hexpass:" + words.hex(), "-kdfopt", "hexsalt:" + salt.hex(),
         "-kdfopt", "hexad:" + b"Theos lock 1".hex(), "-kdfopt", f"iter:{passes}", "-kdfopt", f"memcost:{memory}", "-kdfopt", f"lanes:{lanes}", "ARGON2ID"],
        capture_output=True, check=True).stdout
    assert len(out) == 32
    return out


def unlock(locked, words=None, key=None):
    assert locked[:10] == b"THEOSLOCK\0", "not a locked file"
    version, cipher, chunk, count = locked[10:14]
    assert version == 1 and cipher == 1
    file_id, prefix = locked[14:30], locked[30:49]
    at = 49
    file_key = None
    for _ in range(count):
        begins = at
        kind, length = locked[at], struct.unpack_from("<H", locked, at + 1)[0]
        body = locked[at + 3:at + 3 + length]
        at += 3 + length
        if kind not in (1, 2):
            continue
        b = 1 + body[0]
        slot_key = None
        if kind == 1:
            memory, passes, lanes = struct.unpack_from("<IIB", body, b)
            salt = body[b + 9:b + 25]
            b += 25
            if words is not None:
                slot_key = argon2id(words, salt, memory, passes, lanes)
        elif key is not None:
            slot_key = key
        own = locked[begins:begins + 3 + b]
        nonce, wrapped = body[b:b + 24], body[b + 24:b + 72]
        assert b + 72 == length
        if slot_key and file_key is None:
            file_key = xopen(slot_key, nonce, locked[:13] + file_id + own, wrapped)
    assert file_key is not None, "that doesn't open it"
    covered = hashlib.blake2b(b"Theos lock 1 header" + locked[:at], digest_size=32).digest()
    about_len = struct.unpack_from("<H", locked, at)[0]
    notes = xopen(file_key, prefix + struct.pack(">I", 0xFFFFFFFF) + b"\x02", covered, locked[at + 2:at + 2 + about_len + 16])
    assert notes is not None, "the notes have been changed"
    about, n = {}, 0
    while n < len(notes):
        what, length = notes[n], struct.unpack_from("<H", notes, n + 1)[0]
        about[what] = notes[n + 3:n + 3 + length]
        n += 3 + length
    at += 2 + about_len + 16
    body = locked[at:]
    whole = (1 << chunk) + 16
    pieces = max(1, -(-len(body) // whole))
    out = b""
    for k in range(pieces):
        piece = xopen(file_key, prefix + struct.pack(">I", k) + (b"\x01" if k + 1 == pieces else b"\x00"), covered, body[k * whole:(k + 1) * whole])
        assert piece is not None, f"piece {k} has been changed, or the file cut short"
        out += piece
    return about, out


if __name__ == "__main__":
    args = sys.argv[1:]
    locked = open(args[0], "rb").read()
    if args[1] == "--key":
        about, plain = unlock(locked, key=bytes.fromhex(args[2]))
        rest = args[3:]
    else:
        about, plain = unlock(locked, words=args[1].encode())
        rest = args[2:]
    print("name:", about.get(1, b"").decode(), " date:", struct.unpack("<I", about.get(2, b"\0\0\0\0"))[0], " holds:", about.get(3, b"\0")[0], " bytes:", len(plain))
    if rest:
        open(rest[0], "wb").write(plain)
