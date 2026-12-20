#!/usr/bin/env python3
"""Project-map generator v2 — module map, functions, line ranges, dependency tree.

Usage: python3 .tools/gen_map.py   (run from the repo root)
Output: docs/src/generated/project_map.md (included by the mdBook site).
"""
import os, re, datetime
from collections import defaultdict

SRC = "src"
OUT = "docs/src/generated/project_map.md"

BANGDOC_RE = re.compile(r'^\s*//!\s?(.*)$')
DOC_RE = re.compile(r'^\s*///!?\s?(.*)$')
ATTR_RE = re.compile(r'^\s*#\[.*\]\s*$')
FN_RE = re.compile(r'^\s*(pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?(?:const\s+)?fn\s+(\w+)(.*)$')
TYPE_RE = re.compile(r'^\s*(pub(?:\([^)]*\))?\s+)?(struct|enum|trait|union|type)\s+(\w+)')
IMPL_RE = re.compile(r'^\s*(pub(?:\([^)]*\))?\s+)?impl(<[^>]*>)?\s*([^{]+?)\s*\{?\s*$')
MOD_RE = re.compile(r'^\s*(pub(?:\([^)]*\))?\s+)?mod\s+(\w+)')
CONST_RE = re.compile(r'^\s*(pub(?:\([^)]*\))?\s+)?(const|static)\s+([A-Z_0-9]+)')

ICON = {"fn": "f", "struct": "S", "enum": "E", "trait": "T", "type": "=", "mod": "#", "const": "C"}


# ---------- string/comment/brace-aware scanner ----------
def scan_line(line, st):
    """Return list of (idx, char) for '{' and '}' outside comments/strings."""
    out, i, n = [], 0, len(line)
    while i < n:
        c = line[i]
        if st["in_block"]:
            if c == '/' and i + 1 < n and line[i+1] == '*':
                st["depth"] += 1; i += 2; continue
            if c == '*' and i + 1 < n and line[i+1] == '/':
                st["depth"] -= 1
                if st["depth"] == 0: st["in_block"] = False
                i += 2; continue
            i += 1; continue
        if st["in_string"]:
            if st["raw"]:
                if c == '"':
                    h = 0
                    while i + 1 + h < n and line[i+1+h] == '#': h += 1
                    if h == st["raw"]:
                        st["in_string"] = False; st["raw"] = 0
                        i += 1 + h; continue
                i += 1; continue
            if c == '\\':
                i += 2; continue
            if c == '"':
                st["in_string"] = False; i += 1; continue
            i += 1; continue
        if c == '/' and i + 1 < n:
            if line[i+1] == '/':
                break
            if line[i+1] == '*':
                st["in_block"] = True; st["depth"] = 1; i += 2; continue
        if c == 'r':
            j, h = i + 1, 0
            while j < n and line[j] == '#': h += 1; j += 1
            if j < n and line[j] == '"':
                st["in_string"] = True; st["raw"] = h; i = j + 1; continue
        if c == '"':
            st["in_string"] = True; st["raw"] = 0; i += 1; continue
        if c in "{}":
            out.append((i, c))
        i += 1
    return out


def find_end(events, idx, lines):
    """Find the closing line of an item: brace-matching from the first '{', or ';' at depth 0."""
    depth = 0
    for li in range(idx, len(lines)):
        for _, c in events[li]:
            if c == '{':
                depth += 1
            elif c == '}':
                depth -= 1
                if depth == 0:
                    return li + 1
        # ';' outside braces (type/const/fn-signature-trait/mod)
        if depth == 0:
            stripped = lines[li].strip()
            if stripped.endswith(';') and '{' not in stripped:
                return li + 1
    return len(lines)


def parse_file(filepath):
    file_docs, items = [], []
    with open(filepath, encoding="utf-8") as f:
        lines = f.read().splitlines()
    st = {"in_block": False, "depth": 0, "in_string": False, "raw": 0}
    events = [scan_line(l, st) for l in lines]
    buf, buf_start = [], None
    for idx, line in enumerate(lines):
        ln = idx + 1
        bd = BANGDOC_RE.match(line)
        if bd and not items:
            file_docs.append(bd.group(1).strip()); continue
        d = DOC_RE.match(line)
        if d:
            if buf_start is None: buf_start = ln
            buf.append(d.group(1).strip()); continue
        if ATTR_RE.match(line) and buf:
            continue
        if line.strip() == "":
            buf, buf_start = [], None; continue
        kind = sig = None
        fm, tm = FN_RE.match(line), TYPE_RE.match(line)
        im, mm, cm = IMPL_RE.match(line), MOD_RE.match(line), CONST_RE.match(line)
        if fm:
            vis = "pub " if "pub" in line.split("fn")[0] else ""
            kind, name = "fn", fm.group(2)
            sig = f"{vis}fn {name}{fm.group(3).split(chr(123))[0].rstrip()}"
        elif tm:
            vis = "pub " if "pub" in line.split(tm.group(2))[0] else ""
            kind, name = tm.group(2), tm.group(3)
            sig = f"{vis}{kind} {name}"
        elif im and not fm:
            kind, name, sig = "impl", im.group(3).strip(), f"impl {im.group(3).strip()}"
        elif mm and not fm:
            kind, name, sig = "mod", mm.group(2), f"mod {mm.group(2)}"
        elif cm and not fm:
            kind, name, sig = "const", cm.group(3), f"{cm.group(2)} {cm.group(3)}"
        if kind:
            start = buf_start if buf_start else ln
            end = find_end(events, idx, lines)
            if kind == "fn":
                # multi-line signature: join from the first line to the first '{' (body opener)
                l2 = end - 1
                for l2 in range(idx, end):
                    if any(c == "{" for _, c in events[l2]):
                        break
                text = " ".join(s.strip() for s in lines[idx:min(l2 + 1, end)])
                sig = text.split("{")[0].rstrip()
            body = "\n".join(lines[ln-1:end])
            items.append({"kind": kind, "name": name, "sig": sig[:130],
                          "purpose": buf[0] if buf else "",
                          "start": start, "end": end, "body": body,
                          "file": filepath})
        buf, buf_start = [], None
    return file_docs, items


def module_path(filepath):
    rel = os.path.relpath(filepath, SRC)
    parts = rel.split(os.sep)
    parts = parts[:-1] if parts[-1] == "mod.rs" else parts[:-1] + [parts[-1][:-3]]
    return "crate" if not parts else "crate::" + "::".join(parts)


def main():
    tree = defaultdict(list)
    all_items = []
    for root, dirs, files in os.walk(SRC):
        dirs[:] = sorted(d for d in dirs if d not in ("target",))
        for fn in sorted(files):
            if fn.endswith(".rs"):
                fp = os.path.join(root, fn)
                docs, items = parse_file(fp)
                mod = module_path(fp)
                tree[mod].append((fp, docs, items))
                all_items.extend(items)

    # ---- project type index: name -> {module} ----
    type_index = defaultdict(set)
    for it in all_items:
        if it["kind"] in ("struct", "enum", "trait", "type", "union"):
            type_index[it["name"]].add(module_path(it["file"]))

    # ---- dependency extraction ----
    names = sorted(type_index, key=len, reverse=True)
    pat = {n: re.compile(r"\b" + re.escape(n) + r"\b") for n in names}
    ref_count = defaultdict(int)
    total_deps = 0
    for it in all_items:
        deps = []
        own_mod = module_path(it["file"])
        for n in names:
            if n == it["name"]:
                continue
            if pat[n].search(it["body"]):
                mods = sorted(type_index[n])
                deps.append((n, mods))
                ref_count[n] += 1
        total_deps += len(deps)
        it["deps"] = deps

    # ---- render ----
    total = documented = 0
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    out = ["# Project Map — module map, functions & dependencies of `dbx`", "",
           "> **DO NOT edit manually.** Auto-generated by `.tools/gen_map.py`.",
           "> Regenerate: `python3 .tools/gen_map.py`", "",
           f"_Generated: {datetime.date.today().isoformat()}_", ""]

    mods = sorted(tree.keys(), key=lambda m: (m.count("::"), m))
    body = []
    for mod in mods:
        body.append(f"## `{mod}`")
        body.append("")
        for fp, docs, items in tree[mod]:
            rel = os.path.relpath(fp, ".")
            body.append(f"### `{rel}`")
            if docs:
                body.append(f"> {' '.join(docs[:2])}")
                body.append("")
            for it in items:
                rng = f" `(L{it['start']}-L{it['end']})`"
                if it["kind"] == "impl":
                    body.append(f"- **`{it['sig']}`**{rng}" + (f" — _{it['purpose']}_" if it["purpose"] else ""))
                    continue
                icon = ICON.get(it["kind"], "?")
                tag = f" — _{it['purpose']}_" if it["purpose"] else " _(undocumented)_"
                body.append(f"- **[{icon}]** `{it['sig']}`{tag}{rng}")
                total += 1
                if it["purpose"]:
                    documented += 1
                if it["deps"]:
                    shown = it["deps"][:10]
                    extra = len(it["deps"]) - len(shown)
                    parts = []
                    for n, mods_ in shown:
                        parts.append(f"`{n}`→`{','.join(m.replace('crate::','') or 'crate' for m in mods_)}`")
                    more = f" +{extra}" if extra > 0 else ""
                    body.append(f"  - deps: {' · '.join(parts)}{more}")
            body.append("")

    stats = (f"_Stats: {len(tree)} modules · {total} items · {documented}/{total} "
             f"({100*documented//max(total,1)}%) documented · {total_deps} dependencies_")
    out.append(stats)
    out.append("")

    # ---- dependency highlights ----
    body.append("## Dependency highlights")
    body.append("")
    body.append("_Project types most often referenced by other items:_")
    body.append("")
    for n, cnt in sorted(ref_count.items(), key=lambda kv: -kv[1])[:15]:
        body.append(f"- `{n}` ×{cnt} — defined in {', '.join(f'`{m}`' for m in sorted(type_index[n]))}")
    body.append("")

    out.extend(body)
    with open(OUT, "w", encoding="utf-8") as f:
        f.write("\n".join(out) + "\n")
    print(f"OK -> {OUT}: {len(tree)} modul, {total} item, {documented} docs ({100*documented//max(total,1)}%), {total_deps} deps")


if __name__ == "__main__":
    main()
