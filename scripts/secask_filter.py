"""Validate SecAsk training data against the secask documentation catalogue.

    python scripts/secask_filter.py secask/seed/secask_tasks.jsonl

Reads {"question", "command"} (or workflow {"steps"}) records and rejects every
command the secask catalogue cannot confirm: unknown programs, undocumented
options, unparsable shell. This is the same check answers get at runtime, run on
training candidates so wrong generations never become training data.

Requires the secask index: run `lxask sec --rebuild` once first (or any `lxask sec`
use builds it). Set LXASK_SEC_INDEX to point at another copy.
"""

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "src"))

from lxask.validate import check, load_catalog  # noqa: E402


def index_path() -> Path:
    import os

    if os.environ.get("LXASK_SEC_INDEX"):
        return Path(os.environ["LXASK_SEC_INDEX"])
    return Path.home() / ".local" / "share" / "lxask" / "secask.sqlite"


def problems(command: str, catalog, syntax: bool) -> list[str]:
    return [f"{issue.kind}: {issue.detail}" for issue in check(command, catalog, syntax=syntax)]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("files", nargs="+", type=Path, help="jsonl files of training candidates")
    parser.add_argument("--syntax", action="store_true", help="also parse every command with bash -n (slower)")
    parser.add_argument("--keep", type=Path, help="write accepted records here instead of stdout")
    args = parser.parse_args()

    catalog = load_catalog(index_path())
    if catalog is None:
        sys.exit(f"no catalogue in {index_path()}; run `lxask sec --rebuild` first")

    kept, rejected = [], []
    for file in args.files:
        for line in file.read_text().splitlines():
            if not line.strip():
                continue
            record = json.loads(line)
            commands = [step.get("command", "") for step in record.get("steps", [])] or [record.get("command", "")]
            reasons = [reason for command in commands for reason in problems(command, catalog, args.syntax)]
            (rejected if reasons else kept).append((record, reasons))

    out = args.keep.open("w") if args.keep else sys.stdout
    for record, _ in kept:
        out.write(json.dumps(record) + "\n")
    print(f"kept {len(kept)}, rejected {len(rejected)}", file=sys.stderr)
    for record, reasons in rejected[:20]:
        print(f"  rejected: {(record.get('command') or record.get('steps', [{}])[0].get('command', ''))[:80]} — {reasons[0]}", file=sys.stderr)


if __name__ == "__main__":
    main()
