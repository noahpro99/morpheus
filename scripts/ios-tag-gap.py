#!/usr/bin/env python3
"""#971: the test tags the Android e2e suite uses that the iOS app has no accessibility identifier for.
Reads ../morpheus-e2e-work/tests (`By::tag("x")`, `By::Tag(format!("x-{..}"))`, `app.tap_row("list", ..)`) and apps/ios/Morpheus (`accessibilityIdentifier("x")`,
`"x-\\(..)"` interpolations). A dynamic tag (a prefix before `{` or `\\(`) matches by prefix. Usage: scripts/ios-tag-gap.py [E2E_DIR] [--by-file]"""
import re, sys
from collections import defaultdict
from pathlib import Path

root = Path(__file__).resolve().parent.parent
e2e = Path(next((a for a in sys.argv[1:] if not a.startswith("--")), Path.home() / "repos/morpheus-e2e-work")) / "tests"
tag_re = re.compile(r'By::(?:tag|Tag)\(\s*(?:&?format!\()?\s*"([^"]+)"')
used = defaultdict(set)
for f in sorted(e2e.glob("android_*.rs")):
    for m in tag_re.finditer(f.read_text()):
        used[m.group(1)].add(f.stem)

ids = set()
for f in (root / "apps/ios/Morpheus").glob("*.swift"):
    for m in re.finditer(r'accessibilityIdentifier\(\s*"([^"]+)"', f.read_text()):
        ids.add(m.group(1))
static = {i for i in ids if "\\(" not in i}
prefixes = {i.split("\\(")[0] for i in ids if "\\(" in i}

def has(tag):
    base = tag.split("{")[0]
    if "{" in tag:
        return any(p.startswith(base) or base.startswith(p) for p in prefixes) or any(s.startswith(base) for s in static)
    return tag in static or any(tag.startswith(p) and p for p in prefixes)

missing = {t: f for t, f in used.items() if not has(t)}
print(f"{len(used)} tags used by the Android e2e tests, {len(used) - len(missing)} have an iOS identifier, {len(missing)} do not.")
for tag in sorted(missing):
    print(f"  {tag:<48} {', '.join(sorted(missing[tag])[:3])}{' ...' if len(missing[tag]) > 3 else ''}")
