#!/usr/bin/env python3
"""Print the centre "x y" of the first on-screen node whose text or
content-desc matches the label (exact first, then prefix). Exit 1 if none."""
import re
import sys
import xml.etree.ElementTree as ET

path, label = sys.argv[1], sys.argv[2].lower()
nodes = list(ET.parse(path).getroot().iter("node"))

def names(n):
    return [(n.get("text") or "").strip().lower(), (n.get("content-desc") or "").strip().lower()]

def centre(n):
    x1, y1, x2, y2 = map(int, re.findall(r"\d+", n.get("bounds", "[0,0][0,0]")))
    return (x1 + x2) // 2, (y1 + y2) // 2, (x2 - x1) * (y2 - y1)

for test in (lambda s: s == label, lambda s: s.startswith(label)):
    hits = [n for n in nodes if any(test(s) for s in names(n) if s)]
    hits = [h for h in hits if centre(h)[2] > 0]
    if hits:
        x, y, _ = centre(hits[0])
        print(x, y)
        sys.exit(0)
sys.exit(1)
