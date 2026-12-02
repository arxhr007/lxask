"""Generate predictions from real client sessions for exec_eval.py --commands."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

from verifier_comparison import rows, write_rows


def generate(binary, tasks, out):
    # Explicit assets let a private temporary HOME use the same files as the install.
    data = Path(os.environ.get("LXASK_HOME", Path.home() / ".local/share/lxask"))
    with tempfile.TemporaryDirectory(prefix="lxask-refinement-") as tmp:
        env = {**os.environ, "LXASK_HOME": tmp, "XDG_RUNTIME_DIR": tmp, "LXASK_SERVER": "",
               "LXASK_SERVE": "auto", "LXASK_HISTORY": "on", "LXASK_UPDATE_CHECK": "off"}
        for key, name in [("MODEL", "model.gguf"), ("INDEX", "docs.sqlite"), ("EMBED_MODEL", "embed.gguf"),
                          ("ADAPTER", "restrict.gguf"), ("PRECISION", "precision.gguf")]:
            env.setdefault(f"LXASK_{key}", str(data / name))
        predictions = []
        try:
            for i, task in enumerate(rows(tasks)):
                env["LXASK_SESSION"] = str(i)
                record = Path(tmp) / "sessions" / f"named-{i}.json"
                turns = []
                for flags, request in [([], task["initial"]), *((["--refine"], e) for e in task["edits"])]:
                    if record.exists():
                        before = record.read_bytes()
                    else:
                        before = None
                    result = subprocess.run([binary, *flags, "--", request], env=env,
                                            capture_output=True, text=True, timeout=600)
                    if result.returncode or not record.exists() or record.read_bytes() == before:
                        turns.append({"input": request, "error": result.stderr or result.stdout})
                        break
                    turns.append({"input": request, **json.loads(record.read_text())})
                last = turns[-1]
                predictions.append({"id": task["id"], "command": " && ".join(last.get("commands", [])), "turns": turns})
        finally:
            subprocess.run([binary, "--stop"], env=env, capture_output=True, timeout=30)
        out.parent.mkdir(parents=True, exist_ok=True)
        write_rows(out, predictions)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tasks", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--binary", default="lxask")
    args = parser.parse_args()
    generate(args.binary, args.tasks, args.out)
