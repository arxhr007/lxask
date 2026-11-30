"""Expand SecAsk task seeds into natural-language requests — no teacher model needed.

    python scripts/secask_expand.py secask/seed/secask_tasks.jsonl --out data/secask_tasks.jsonl

Each seed's question is an imperative title ("kerberoast every SPN account"). This
wraps it in the phrasings people actually type: bare requests, "how do i", "i need
to", and tool-named variants ("kerberoast every spn account with impacket"). Commands
are copied unchanged — expansion only varies the request side, so wrong commands can
never be invented here. Validate the result with secask_filter.py before training.
"""

import argparse
import hashlib
import json
import sys
from pathlib import Path

TEMPLATES = [
    "how do i {t}",
    "how can i {t}",
    "i need to {t}",
    "i want to {t}",
    "how to {t}",
    "what's the best way to {t}",
    "is there a way to {t}",
    "show me how to {t}",
    "help me {t}",
    "can you {t}",
]

TOOL_TEMPLATES = [
    "{t} with {tool}",
    "{t} using {tool}",
    "use {tool} to {t}",
    "how do i {t} with {tool}",
]


def expand(seed: dict, rng_seed: int) -> list[dict]:
    """The original record plus up to three paraphrased variants of its question."""
    title = seed["question"].strip()
    task = title[0].lower() + title[1:] if title else title
    tool = seed.get("cmd", "")
    seen = {title.casefold()}
    records = [{"question": title, "command": seed["command"], "source": "secask-seed"}]

    pool = [t.format(t=task) for t in TEMPLATES]
    if tool:
        pool += [t.format(t=task, tool=tool) for t in TOOL_TEMPLATES]

    # deterministic pick per seed so runs are reproducible
    start = rng_seed % len(pool)
    wanted = 3
    for candidate in pool[start:] + pool[:start]:
        if wanted == 0:
            break
        if candidate.casefold() in seen:
            continue
        seen.add(candidate.casefold())
        records.append({"question": candidate, "command": seed["command"], "source": "secask-expand"})
        wanted -= 1
    return records


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("seeds", type=Path)
    parser.add_argument("--out", type=Path, help="defaults to stdout")
    args = parser.parse_args()

    out = args.out.open("w", encoding="utf-8") if args.out else sys.stdout
    count = 0
    for line in args.seeds.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        seed = json.loads(line)
        seed_id = int(hashlib.sha256((seed["question"] + seed["command"]).encode()).hexdigest()[:8], 16)
        for record in expand(seed, seed_id):
            out.write(json.dumps(record, ensure_ascii=False) + "\n")
            count += 1
    print(f"{count} records", file=sys.stderr)


if __name__ == "__main__":
    main()
