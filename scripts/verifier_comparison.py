"""Generate paired release predictions, then summarize strict scores from exec_eval.py."""
import argparse
import hashlib
import json
import math
import platform
import shutil
import statistics
import subprocess
import time
from pathlib import Path


def rows(path):
    return [json.loads(line) for line in path.read_text().splitlines() if line.strip()]


def write_rows(path, records):
    with path.open("x") as stream:
        for record in records:
            print(json.dumps(record), file=stream)


def generate(args):
    tasks = rows(args.tasks)
    if not tasks or len({t["id"] for t in tasks}) != len(tasks):
        raise ValueError("expected nonempty tasks with unique IDs")
    args.out.mkdir(parents=True, exist_ok=False)
    binary = shutil.which(args.binary)
    if not binary:
        raise ValueError(f"missing binary: {args.binary}")
    if any(t.get("edits") for t in tasks):
        raise ValueError("use the refinement runner for tasks with edits")
    questions = args.out / "questions.jsonl"
    write_rows(questions, ({"q": t["q"]} for t in tasks))
    empty = args.out / "empty.jsonl"
    empty.touch()
    info = {"release": subprocess.check_output([binary, "--version"], text=True).strip(),
            "binary_sha256": hashlib.sha256(Path(binary).read_bytes()).hexdigest(),
            "platform": platform.platform(), "cpu": next((line.split(":", 1)[1].strip()
            for line in Path("/proc/cpuinfo").read_text().splitlines() if line.startswith("model name")), ""),
            "threads": args.threads, "tasks_sha256": hashlib.sha256(args.tasks.read_bytes()).hexdigest()}
    from lxask import config
    info["assets_sha256"] = {}
    for file in [config.model_path(), config.index_path(), config.embed_model_path(), config.adapter_path(), config.precision_adapter_path()]:
        if file and file.is_file():
            with file.open("rb") as asset:
                info["assets_sha256"][file.name] = hashlib.file_digest(asset, "sha256").hexdigest()
    for variant, flag in [("off", "--no-verify"), ("on", "--verify")]:
        command = [binary, "batch", "--threads", str(args.threads), flag]
        start = time.monotonic()
        subprocess.run([*command, empty, args.out / f"{variant}-empty.jsonl"], check=True)
        cold = time.monotonic() - start
        size = args.out / f"{variant}-rss.txt"
        output = args.out / f"{variant}-raw.jsonl"
        subprocess.run(["/usr/bin/time", "-o", size, "-f", "%M", *command, questions, output], check=True)
        answers = rows(output)
        if [a["q"] for a in answers] != [t["q"] for t in tasks]:
            raise ValueError("missing or out-of-order predictions")
        for answer in answers:
            if "error" in answer:
                raise RuntimeError(f"batch failed for {answer['q']}: {answer['error']}")
        times = sorted(a["seconds"] for a in answers)
        info[variant] = {"startup_seconds": cold, "peak_rss_kib": int(size.read_text()),
                         "warm_median_seconds": statistics.median(times),
                         "warm_p95_seconds": times[math.ceil(.95 * len(times)) - 1]}
        write_rows(args.out / f"{variant}-commands.jsonl", (
            {"id": t["id"], "command": " && ".join(s["command"] for s in a.get("steps", []) if s["command"])}
            for t, a in zip(tasks, answers, strict=True)))
    (args.out / "machine.json").write_text(json.dumps(info, indent=2) + "\n")


def compare(off, on):
    def by_id(path):
        data = rows(path)
        result = {r["id"]: r["success"] for r in data}
        if not result or len(result) != len(data) or any(type(v) is not bool for v in result.values()):
            raise ValueError("invalid or duplicated strict scores")
        return result
    a, b = by_id(off), by_id(on)
    if a.keys() != b.keys():
        raise ValueError("different tasks in the two runs")
    return {"tasks": len(a), "solved_off": sum(a.values()), "solved_on": sum(b.values()),
            "wrong_to_right": [k for k in a if not a[k] and b[k]],
            "right_to_wrong": [k for k in a if a[k] and not b[k]],
            "failed_both": [k for k in a if not a[k] and not b[k]]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    gen = modes.add_parser("generate")
    gen.add_argument("tasks", type=Path)
    gen.add_argument("out", type=Path)
    gen.add_argument("--binary", default="lxask")
    gen.add_argument("--threads", type=int, default=4)
    summary = modes.add_parser("compare")
    summary.add_argument("off", type=Path)
    summary.add_argument("on", type=Path)
    args = parser.parse_args()
    if args.mode == "generate":
        generate(args)
    else:
        print(json.dumps(compare(args.off, args.on), indent=2))
