"""What the app puts on Drive (crates/scripts-core/src/seal.rs), written once more on its own, so that the trials see
whether the file is what it is said to be: HKDF-SHA256, and ChaCha20-Poly1305 of RFC 8439."""
import hashlib, hmac, json, secrets, struct

LETTERS = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"


def key_of(code):
    n = 0
    for c in code.replace("-", ""):
        n = n << 5 | LETTERS.index(c)
    assert len(code) == 34 and n & 0xFFF == int.from_bytes(hashlib.sha256(b"perecix-scripts code" + (n >> 12).to_bytes(16, "big")).digest()[:2], "big") >> 4
    return (n >> 12).to_bytes(16, "big")


def derive(key, salt, what, size):
    prk = hmac.digest(b"perecix-scripts drive " + what + salt, key, "sha256")
    return hmac.digest(prk, what + b"\1", "sha256")[:size]


def block(key, counter):
    s = list(struct.unpack("<16I", b"expand 32-byte k" + key + struct.pack("<I", counter) + bytes(12)))
    x = s[:]
    for _ in range(10):
        for a, b, c, d in ((0, 4, 8, 12), (1, 5, 9, 13), (2, 6, 10, 14), (3, 7, 11, 15), (0, 5, 10, 15), (1, 6, 11, 12), (2, 7, 8, 13), (3, 4, 9, 14)):
            for p, q, r, by in ((a, b, d, 16), (c, d, b, 12), (a, b, d, 8), (c, d, b, 7)):
                x[p] = x[p] + x[q] & 0xFFFFFFFF
                v = x[r] ^ x[p]
                x[r] = (v << by | v >> 32 - by) & 0xFFFFFFFF
    return struct.pack("<16I", *(a + b & 0xFFFFFFFF for a, b in zip(x, s)))


def crypt(key, data):
    return b"".join(bytes(a ^ b for a, b in zip(data[i:i + 64], block(key, 1 + i // 64))) for i in range(0, len(data), 64))


def tag(key, about, data):
    one = block(key, 0)
    r, s = int.from_bytes(one[:16], "little") & 0x0FFFFFFC0FFFFFFC0FFFFFFC0FFFFFFF, int.from_bytes(one[16:32], "little")
    pad = lambda b: b + bytes(-len(b) % 16)
    all_, n = pad(about) + pad(data) + struct.pack("<QQ", len(about), len(data)), 0
    for i in range(0, len(all_), 16):
        n = (n + int.from_bytes(all_[i:i + 16] + b"\1", "little")) * r % (2**130 - 5)
    return (n + s & 2**128 - 1).to_bytes(16, "little")


def open_(code, file):
    key, f = key_of(code), json.loads(file)
    assert set(f) == {"format", "key", "salt", "data"} and f["format"] == 2 and f["key"] == derive(key, b"", b"id", 8).hex()
    own, data = derive(key, bytes.fromhex(f["salt"]), b"content", 32), bytes.fromhex(f["data"])
    assert tag(own, f"perecix-scripts 2 {f['key']}".encode(), data[:-16]) == data[-16:]
    return crypt(own, data[:-16]).decode()


def seal(code, text):
    key, salt = key_of(code), secrets.token_bytes(32)
    id_, own = derive(key, b"", b"id", 8).hex(), derive(key, salt, b"content", 32)
    data = crypt(own, text.encode())
    return json.dumps({"format": 2, "key": id_, "salt": salt.hex(), "data": (data + tag(own, f"perecix-scripts 2 {id_}".encode(), data)).hex()}).encode()
