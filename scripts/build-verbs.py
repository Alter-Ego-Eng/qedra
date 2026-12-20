#!/usr/bin/env python3
"""Build the verb table compiled into qed (crates/model/data/verbs.tsv) from
the word table that scripts/fetch-lexicon.sh builds:

    build-verbs.py LEXICON.tsv NOTICE OUT.tsv

qed reads only two things of VerbNet and WordNet without the full table:
which verbs take an object (a VerbNet class of theirs has a frame
"NP:... V NP:..."), and the irregular forms of verbs (`held`, `bought`).
Both fit in about 60 KB, searched in place by binary search: nothing is
parsed when qed starts. Records, tab-separated, sorted:

    g  FORM  LEMMA,...    the verbs an irregular form is a form of
    t  LEMMA              a verb that takes an object

The header carries the notices of both sources, as their licences ask.
"""
import sys


def main():
    table, notice, out = sys.argv[1:4]
    classes, frames, forms, stamp = {}, {}, {}, None
    with open(table, encoding="utf-8") as f:
        for line in f:
            p = line.rstrip("\n").split("\t")
            if p[0].startswith("# sources:"):
                stamp = p[0][2:]
            elif p[0] == "c":
                classes[p[1]] = p[2].split(",")
            elif p[0] == "r":
                frames.setdefault(p[1], []).append(p[2])
            elif p[0] == "f":
                for form in p[2].split(","):
                    forms.setdefault(form, set()).add(p[1])
    if stamp is None:
        sys.exit("not a word table: no sources line")
    transitive = {
        m
        for c, fs in frames.items()
        if any(f.startswith("NP:") and " V NP:" in f for f in fs)
        for m in classes.get(c, [])
    }
    rows = sorted(
        {"g\t%s\t%s" % (f, ",".join(sorted(ls))) for f, ls in forms.items()}
        | {"t\t%s" % v for v in transitive}
    )
    with open(notice, encoding="utf-8") as f:
        notes = f.read().rstrip("\n").split("\n")
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        f.write("# qed verbs 1\n")
        f.write("# " + stamp + "\n")
        f.write("# Built by scripts/build-verbs.py from the word table of\n")
        f.write("# scripts/fetch-lexicon.sh: verbs that take an object (VerbNet)\n")
        f.write("# and irregular verb forms (Open English WordNet).\n")
        f.write("#\n")
        for n in notes:
            f.write(("# " + n).rstrip() + "\n")
        for r in rows:
            f.write(r + "\n")


if __name__ == "__main__":
    main()
