"""Diff two inflated /fo/ payloads (output of fo_decrypt.py) as printable strings.

Usage:
  python3 tools/fo_diff.py <a.json> <b.json> [--min 4]

Prints strings only in a, only in b, and a count summary. Useful to compare a
solver payload against a real Chrome capture (tools/cdp-capture.py).
"""
import sys, re

def strings(path, min_len=4):
    data = open(path, "rb").read()
    out = set()
    for match in re.finditer(rb"[\x20-\x7e]{%d,}" % min_len, data):
        out.add(match.group(0).decode("ascii", "replace"))
    for match in re.finditer(rb"(?:[\xe0-\xef][\x80-\xbf]{2}|[\x20-\x7e]){%d,}" % min_len, data):
        try:
            out.add(match.group(0).decode("utf-8"))
        except Exception:
            pass
    return out

if __name__ == "__main__":
    if len(sys.argv) < 3:
        print(__doc__)
        sys.exit(2)
    min_len = 4
    if "--min" in sys.argv:
        min_len = int(sys.argv[sys.argv.index("--min") + 1])
    a = strings(sys.argv[1], min_len)
    b = strings(sys.argv[2], min_len)
    only_a = sorted(a - b)
    only_b = sorted(b - a)
    print(f"a={len(a)} b={len(b)} only_a={len(only_a)} only_b={len(only_b)}")
    print("== only in", sys.argv[1])
    for s in only_a:
        print("  ", s[:200])
    print("== only in", sys.argv[2])
    for s in only_b:
        print("  ", s[:200])
