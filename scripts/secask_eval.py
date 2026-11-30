"""Evaluate SecAsk against evalsets/secask.jsonl through `lxask sec --batch`.

    python scripts/secask_eval.py
    python scripts/secask_eval.py --binary ~/bin/lxask --limit 10
    python scripts/secask_eval.py --show-wrong

Each case passes when any generated command uses one of the case's acceptable programs
(the first word of the command, after shell wrappers like sudo). Scoring mirrors
eval.py's per-set reporting: a rate per category and overall. Nothing here judges
whether the flags are right — that is what the validator in the answer path is for.
"""

import argparse
import json
import subprocess
import sys
from pathlib import Path

SETS = Path(__file__).resolve().parent.parent / "evalsets" / "secask.jsonl"

WRAPPERS = {"sudo", "env", "xargs", "timeout", "nice", "stdbuf", "command"}


def programs(command: str) -> list[str]:
    """First word of each pipeline/step segment, shell wrappers skipped."""
    found = []
    for segment in command.replace("&&", "|").replace(";", "|").split("|"):
        words = segment.strip().split()
        while words and (words[0] in WRAPPERS or "=" in words[0] and not words[0].startswith("-")):
            words = words[1:]
        if words:
            found.append(words[0])
    return found


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--binary", type=Path, default="lxask", help="the lxask binary to evaluate")
    parser.add_argument("--set", type=Path, default=SETS)
    parser.add_argument("--limit", type=int, help="only the first N cases")
    parser.add_argument("--show-wrong", action="store_true", help="print the failing cases with their answers")
    parser.add_argument("--no-retry", action="store_true", help="pass --no-retry to lxask sec")
    args = parser.parse_args()

    cases = [json.loads(line) for line in args.set.read_text().splitlines() if line.strip()]
    if args.limit:
        cases = cases[: args.limit]

    command = [str(args.binary), "sec", "--batch"]
    if args.no_retry:
        command.append("--no-retry")
    payload = "\n".join(json.dumps({"q": case["q"]}) for case in cases) + "\n"
    try:
        run = subprocess.run(command, input=payload, capture_output=True, text=True, timeout=3600)
    except FileNotFoundError:
        sys.exit(f"no lxask binary at {args.binary}")

    answers = [json.loads(line) for line in run.stdout.splitlines() if line.strip()]
    if len(answers) < len(cases):
        print(f"warning: {len(cases) - len(answers)} cases got no answer", file=sys.stderr)

    passed, failed = [], []
    for case, answer in zip(cases, answers):
        used = {program for cmd in answer.get("commands", []) for program in programs(cmd)}
        acceptable = set(case["cmds"])
        (passed if used & acceptable else failed).append((case, answer))

    total = len(cases)
    print(f"secask: {len(passed)}/{total} passed ({100.0 * len(passed) / max(total, 1):.0f}%)")
    if args.show_wrong:
        for case, answer in failed:
            print(f"\n  q: {case['q']}\n  wanted one of: {', '.join(case['cmds'])}\n  got: {answer.get('command', '')!r}")
    sys.exit(0 if not failed else 1)


if __name__ == "__main__":
    main()
