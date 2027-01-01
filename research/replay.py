"""Cross-check three untyped closure-dependency queries per closure."""
import argparse
from pathlib import Path


def replay(path):
    seen = {}
    nonempty = pairs = 0
    with path.open(encoding="utf-8") as stream:
        for line_no, line in enumerate(stream, 1):
            name, *fields = line.strip().split("\t")
            owner, node, kind, answer, n, m, *ids = map(int, fields)
            key = name, owner, node
            bits = seen.setdefault(key, {})
            if kind not in range(3) or kind in bits or min(n, m) < 0 or len(ids) != n + m:
                raise ValueError(f"malformed query at line {line_no}")
            hit = bool(set(ids[:n]).intersection(ids[n:]))
            if answer != int(hit):
                raise ValueError(f"unexpected answer at line {line_no}")
            bits[kind] = hit
            nonempty += int(n > 0 and m > 0)
            pairs += n * m
    if not seen or any(len(row) != 3 for row in seen.values()):
        raise ValueError("incomplete closure trace")
    print(f"closures={len(seen)} queries={3 * len(seen)} nonempty={nonempty}")
    print(f"max_pair_checks={pairs} flagged={sum(any(r.values()) for r in seen.values())}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", nargs="?", type=Path, default=Path(__file__).with_name("inputs.tsv"))
    replay(parser.parse_args().path)
