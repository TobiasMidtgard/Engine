#!/usr/bin/env python3
"""Books you can read, from the wiki: wiki/src/lore/books/*.md -> assets/records/rpg/books.json.

Each book's infobox gives its title page (kind, author, when written, what it teaches); the
in-world text is what the page quotes from the book: the blockquotes of its "From the ..."
sections, the prose of "The story", and tables of rules. The wiki's own commentary (what it
tells you, who minds) stays in the wiki. Bold and italics become the UI's [b] and [i] markup;
links keep their words.

    python3 crates/rpg/data/books_from_wiki.py
"""

import json
import os
import re
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
SRC = os.path.join(ROOT, "wiki", "src", "lore", "books")
OUT = os.path.join(ROOT, "assets", "records", "rpg", "books.json")

# Sections whose words are the book's own.
IN_WORLD = re.compile(r"^(from the |the story|the grades)", re.I)


def inline(text):
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"\*\*\*(.+?)\*\*\*", r"[b][i]\1[/i][/b]", text)
    text = re.sub(r"\*\*(.+?)\*\*", r"[b]\1[/b]", text)
    text = re.sub(r"(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])", r"[i]\1[/i]", text)
    return re.sub(r"\s+", " ", text).strip()


def infobox(md):
    m = re.search(r"```infobox\n(.*?)```", md, re.S)
    out = {}
    for line in (m.group(1) if m else "").splitlines():
        if ":" in line:
            k, v = line.split(":", 1)
            out[k.strip().lower()] = v.strip()
    return out


def paragraphs(lines):
    """Blank-line separated paragraphs; quoted lines lose their '> '."""
    out, cur, quoted = [], [], False
    for line in lines + [""]:
        s = line.rstrip()
        q = s.startswith(">")
        if q:
            s = s[1:].lstrip()
        if not s:
            if cur:
                out.append((quoted, " ".join(cur)))
            cur, quoted = [], False
            continue
        if not cur:
            quoted = q
        cur.append(s)
    return out


def table(lines):
    rows = [
        [c.strip() for c in l.strip().strip("|").split("|")]
        for l in lines
        if l.strip().startswith("|") and not re.match(r"^\|[\s|:-]+\|$", l.strip())
    ]
    if len(rows) < 2:
        return []
    head, body = rows[0], rows[1:]
    out = []
    for r in body:
        first = inline(r[0]).replace("[b]", "").replace("[/b]", "")
        rest = ". ".join(inline(c).rstrip(".") for c in r[1:]) + "."
        out.append(f"[b]{head[0]} {first}.[/b] {rest}")
    return out


def book(path):
    md = open(path, encoding="utf-8").read()
    box = infobox(md)
    title = re.search(r"^# (.+)$", md, re.M).group(1).strip()
    sections = re.split(r"^## (.+)$", md, flags=re.M)
    chapters = []
    for name, body in zip(sections[1::2], sections[2::2]):
        if not IN_WORLD.match(name.strip()):
            continue
        lines = body.splitlines()
        text = table(lines)
        rest = [l for l in lines if not l.strip().startswith("|")]
        for quoted, p in paragraphs(rest):
            # In "From the ..." only the quotes are the book; elsewhere all of it is.
            if name.lower().startswith("from the") and not quoted:
                continue
            if p.startswith("[!") or p.startswith("```"):
                continue
            text.append(inline(p))
        if text:
            chapters.append({"title": name.strip(), "paragraphs": text})
    return {
        "id": os.path.splitext(os.path.basename(path))[0].replace("-", "_"),
        "title": title,
        "kind": box.get("kind", "Book"),
        "author": box.get("author", ""),
        "written": box.get("written", ""),
        "teaches": box.get("teaches", ""),
        "summary": inline(box.get("summary", "")),
        "chapters": chapters,
    }


def main():
    books = [
        book(os.path.join(SRC, f))
        for f in sorted(os.listdir(SRC))
        if f.endswith(".md") and f != "index.md"
    ]
    books = [b for b in books if b["chapters"]]
    with open(OUT, "w", encoding="utf-8") as f:
        json.dump({"kind": "book", "records": books}, f, indent=1, ensure_ascii=False)
        f.write("\n")
    print(f"{len(books)} books -> {os.path.relpath(OUT, ROOT)}", file=sys.stderr)


if __name__ == "__main__":
    main()
