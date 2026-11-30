"""Build the SecAsk SFT dataset: the same messages the model sees at runtime.

    python scripts/secask_dataset.py data/secask_tasks.jsonl \
        --train-out data/secask_train.jsonl --val-out data/secask_val.jsonl

For every question+command pair the real retriever pulls docs from the secask
index and `lxask.prompt` renders the exact ANSWER conversation — training then
teaches the format against the same context the binary produces live. Runs BM25
retrieval (no encoder needed); that is the documented fallback path.

Requires lxask._core built (`uv sync` or `maturin develop`) and the secask index
(`lxask sec --rebuild`, or any sec use). LXASK_SEC_INDEX points at another copy.
"""

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "src"))

from lxask.prompt import build_messages, format_answer  # noqa: E402
from lxask.retrieve import Retriever  # noqa: E402


def index_path() -> Path:
    if os.environ.get("LXASK_SEC_INDEX"):
        return Path(os.environ["LXASK_SEC_INDEX"])
    return Path.home() / ".local" / "share" / "lxask" / "secask.sqlite"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("files", nargs="+", type=Path, help="jsonl of {" "question" ", " "command" "} records")
    parser.add_argument("--train-out", type=Path, default=Path("data/secask_train.jsonl"))
    parser.add_argument("--val-out", type=Path, default=Path("data/secask_val.jsonl"))
    parser.add_argument("--val-fraction", type=float, default=0.1)
    args = parser.parse_args()

    retriever = Retriever(index_path())
    train, val, seen = [], [], set()
    for file in args.files:
        for line in file.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            record = json.loads(line)
            question, command = record["question"], record["command"]
            if (question.casefold(), command) in seen:
                continue
            seen.add((question.casefold(), command))
            docs = retriever.search(question)
            messages = build_messages(question, docs)
            messages.append({"role": "assistant", "content": format_answer(command)})
            bucket = val if int(hashlib.sha256(question.encode()).hexdigest()[:8], 16) % 100 < args.val_fraction * 100 else train
            bucket.append({"messages": messages})

    for path, rows in ((args.train_out, train), (args.val_out, val)):
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("w", encoding="utf-8") as f:
            for row in rows:
                f.write(json.dumps(row, ensure_ascii=False) + "\n")
    print(f"train {len(train)} -> {args.train_out}; val {len(val)} -> {args.val_out}", file=sys.stderr)


if __name__ == "__main__":
    main()
