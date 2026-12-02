#!/usr/bin/env python3
"""Write the word list mato uses to find a compound's joints (0.2.62).

grout prefers to hyphenate a compound where its parts meet ("Ski-fahren"
over "Skifah-ren"). A point is such a joint when the letters after it form
a known word of four letters or more and those before it one of three or
more, maybe with a joining s. Known words are the document's own and those
of this list, read from $MATO_WORDS or ~/.local/share/mato/words.txt.

The list is every run of letters of three or more that occurs at least
twice in the given Markdown files, lower case, one per line, sorted:

    contrib/mato-words.py ~/src/writing/diary/*.md > ~/.local/share/mato/words.txt

Run it again after a while of writing; nothing else depends on it, and a
missing list only means fewer joints are found.
"""
import collections
import re
import sys

MIN_LEN = 3
MIN_COUNT = 2


def main(paths):
    if not paths:
        sys.exit(__doc__)
    count = collections.Counter()
    for p in paths:
        with open(p, encoding="utf-8") as f:
            for w in re.findall(r"[^\W\d_]+", f.read()):
                if len(w) >= MIN_LEN:
                    count[w.lower()] += 1
    print(f"# words of {len(paths)} files ({MIN_COUNT}+ times), for mato to find a compound's joints")
    for w in sorted(k for k, n in count.items() if n >= MIN_COUNT):
        print(w)


if __name__ == "__main__":
    main(sys.argv[1:])
