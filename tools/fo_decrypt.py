"""Decrypt a dumped /fo/ request body (CF_DUMP_FO) offline.

Usage:
  python3 tools/fo_decrypt.py <req.bin> <zc.bin> <s16hex> <out.pt.bin>

  req.bin   fo-N-req.bin written by CF_DUMP_FO
  zc.bin    key-N-iframe.bin written by CF_DUMP_KEYS (the 128-byte session key)
  s16hex    per-build 16-byte constant (17ee31ac63b7: 64584341535a5447656f4f7272465351)
  out.pt.bin  decrypted payload (zlib raw-deflate stream after a 3-byte prefix)

The decrypted payload is `pt[3:]` raw deflate; the script also writes
`<out.pt.bin>.json` with the decompressed bytes when decompression succeeds.
"""
import sys, struct, zlib

ALPHABET = "kb$nK8tO-y+qurdjvsz2RwGTNApSEg09iJB5aDlICfe7XZMomH6VP3cLxhQ1U4FWY"
REV = {c: i for i, c in enumerate(ALPHABET)}

def b64_decode(text):
    text = text.strip()
    out = bytearray()
    i = 0
    n = len(text)
    while i + 4 <= n:
        v = (REV[text[i]] << 18) | (REV[text[i+1]] << 12) | (REV[text[i+2]] << 6) | REV[text[i+3]]
        out += bytes([(v >> 16) & 255, (v >> 8) & 255, v & 255])
        i += 4
    rem = n - i
    if rem == 2:
        v = (REV[text[i]] << 18) | (REV[text[i+1]] << 12)
        out.append((v >> 16) & 255)
    elif rem == 3:
        v = (REV[text[i]] << 18) | (REV[text[i+1]] << 12) | (REV[text[i+2]] << 6)
        out += bytes([(v >> 16) & 255, (v >> 8) & 255])
    return bytes(out)

def b64_encode(data):
    out = []
    i = 0
    n = len(data)
    while i + 3 <= n:
        v = (data[i] << 16) | (data[i+1] << 8) | data[i+2]
        out.append(ALPHABET[(v >> 18) & 63]); out.append(ALPHABET[(v >> 12) & 63])
        out.append(ALPHABET[(v >> 6) & 63]); out.append(ALPHABET[v & 63])
        i += 3
    rem = n - i
    if rem == 1:
        v = data[i] << 16
        out.append(ALPHABET[(v >> 18) & 63]); out.append(ALPHABET[(v >> 12) & 63])
    elif rem == 2:
        v = (data[i] << 16) | (data[i+1] << 8)
        out.append(ALPHABET[(v >> 18) & 63]); out.append(ALPHABET[(v >> 12) & 63]); out.append(ALPHABET[(v >> 6) & 63])
    return "".join(out)

M = 0xFFFFFFFF
def rotl(x, n): return ((x << n) | (x >> (32 - n))) & M

def um(k, out, off):
    cl = 0
    for _ in range(32):
        cw = cl & 3
        out[off] = (cl + k[cw]) & M; off += 1
        cl = (cl + 2654435769) & M
        cw = (cl >> 11) & 3
        out[off] = (cl + k[cw]) & M; off += 1

def uc(base, block, cache, off):
    cw = 0
    cl = block
    j = 0
    for _ in range(32):
        cw = (cw + (((((cl << 4) & M) ^ (cl >> 5)) + cl) ^ base[j])) & M; j += 1
        cl = (cl + (((((cw << 4) & M) ^ (cw >> 5)) + cw) ^ base[j])) & M; j += 1
    ci = cw
    r3 = cl
    cw = 0
    cl = (block + 1) & 255
    j = 0
    for _ in range(32):
        cw = (cw + (((((cl << 4) & M) ^ (cl >> 5)) + cl) ^ base[j])) & M; j += 1
        cl = (cl + (((((cw << 4) & M) ^ (cw >> 5)) + cw) ^ base[j])) & M; j += 1
    um([ci, r3, cw, cl], cache, off)

def decrypt_block(data, off, sched, soff):
    l = struct.unpack(">I", data[off:off+4])[0]
    r = struct.unpack(">I", data[off+4:off+8])[0]
    j = soff + 63
    for _ in range(32):
        r = (r - (((((l << 4) & M) ^ (l >> 5)) + l) ^ sched[j])) & M; j -= 1
        l = (l - (((((r << 4) & M) ^ (r >> 5)) + r) ^ sched[j])) & M; j -= 1
    return struct.pack(">II", l, r)

def decrypt(body, zc, s16):
    raw = body if isinstance(body, (bytes, bytearray)) else b64_decode(body)
    header = raw[:129]
    pad = header[128]
    ct = raw[129:]
    off = pad * 9 + 40
    key = bytes(a ^ b for a, b in zip(zc[off:off+16], s16))
    k = list(struct.unpack(">4I", key))
    base = [0] * 64
    um(k, base, 0)
    cache = [0] * (256 * 64)
    out = bytearray()
    for block in range(len(ct) // 8):
        slot = block & 255
        if block < 256:
            uc(base, slot, cache, slot * 64)
        out += decrypt_block(ct, block * 8, cache, slot * 64)
    return bytes(header), bytes(out)

def inflate(pt):
    for start in (3, 0, 2, 1):
        try:
            return zlib.decompressobj(-15).decompress(pt[start:])
        except Exception:
            continue
    return None

if __name__ == "__main__":
    if len(sys.argv) < 5:
        print(__doc__)
        sys.exit(2)
    body = open(sys.argv[1], "rb").read()
    zc = open(sys.argv[2], "rb").read()
    s16 = bytes.fromhex(sys.argv[3])
    header, pt = decrypt(body, zc, s16)
    print("header[0:8]:", header[:8].hex(), "pad:", header[128], "pt len:", len(pt), "pt head:", pt[:16].hex())
    open(sys.argv[4], "wb").write(pt)
    plain = inflate(pt)
    if plain is not None:
        open(sys.argv[4] + ".json", "wb").write(plain)
        print("inflated:", len(plain), "bytes ->", sys.argv[4] + ".json", "head:", plain[:24].hex())
    else:
        print("inflate failed (payload may not be deflate)")
