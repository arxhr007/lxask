"""Derive SecAsk training seeds from the curated catalogue — no model API needed.

    python scripts/secask_seed.py > secask/seed/secask_tasks.jsonl
    python scripts/secask_seed.py --scenarios > secask/seed/secask_scenarios.jsonl

Every curated example becomes a single-task training record in the same shape as
seed/generated_tasks.jsonl, and every curated workflow a scenario in the shape of
seed/generated_scenarios.jsonl. These are seeds: expand them with paraphrases
(scripts/generate_data.py style) and validate expansions against the secask index
with filter_generated.py --index ~/.local/share/lxask/secask.sqlite before training.

Because the records derive from the same curated examples the retriever serves,
review them before training: the eval set (evalsets/secask.jsonl) is hand-written
and never overlaps these seeds.
"""

import argparse
import json
import sys
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent / "secask" / "tools"


def load():
    tools, workflows = [], []
    for file in sorted(TOOLS.glob("*.json")):
        data = json.loads(file.read_text(encoding="utf-8"))
        tools.extend(data.get("tools", []))
        workflows.extend(data.get("workflows", []))
    return tools, workflows


def tasks(tools) -> list[dict]:
    records = []
    for tool in tools:
        for example in tool.get("examples", []):
            records.append({
                "cmd": tool["binary"],
                "question": example["title"],
                "command": example["cmd"],
                "source": "secask-seed",
            })
    return records


def scenarios(workflows) -> list[dict]:
    records = []
    for workflow in workflows:
        records.append({
            "area": "cybersecurity",
            "request": workflow["goal"],
            "steps": [
                {"task": step["purpose"], "command": step["cmd"]}
                for step in workflow.get("steps", [])
            ],
            "source": "secask-workflow",
        })
    return records


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--scenarios", action="store_true", help="emit workflow scenarios instead of single tasks")
    args = parser.parse_args()

    tools, workflows = load()
    records = scenarios(workflows) if args.scenarios else tasks(tools)
    for record in records:
        print(json.dumps(record))
    print(f"# {len(records)} records", file=sys.stderr)


if __name__ == "__main__":
    main()
