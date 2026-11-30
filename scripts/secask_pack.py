#!/usr/bin/env python3
"""Write secask/secask-pack.json: the whole catalogue as one {"tools", "workflows"}
document — what `lxask sec --install` downloads. Run after editing secask/tools/."""
import json
from pathlib import Path

root = Path(__file__).resolve().parent.parent
tools_dir = root / "secask" / "tools"

tools = []
workflows = []
for path in sorted(tools_dir.glob("*.json")):
    data = json.loads(path.read_text(encoding="utf-8"))
    if path.name == "workflows.json":
        workflows.extend(data.get("workflows", []))
    else:
        tools.extend(data.get("tools", []))

pack = {"tools": tools, "workflows": workflows}
out = root / "secask" / "secask-pack.json"
out.write_text(json.dumps(pack, indent=1) + "\n", encoding="utf-8")
print(f"{out}: {len(tools)} tools, {len(workflows)} workflows")
