"""Press the explanation shortcut in a real interactive shell and inspect its argv."""
import json
import os
import shutil
import subprocess

import pytest


@pytest.mark.parametrize("shell", ["bash", "zsh", "fish"])
def test_explain_current_buffer(tmp_path, shell):
    pexpect = pytest.importorskip("pexpect")
    binary = os.environ.get("LXASK_TEST_BINARY")
    if not binary or not shutil.which(shell):
        pytest.skip("requires a built lxask and the test shell")

    setup = tmp_path / "widget"
    setup.write_text(subprocess.check_output([binary, "--shell-init", shell], text=True))
    # Capture the exact CLI invocation and simulate an index error on the first call.
    stub = tmp_path / "lxask"
    stub.write_text("""#!/usr/bin/env python3
import json, sys
from pathlib import Path
log = Path("calls")
first = not log.exists()
with log.open("a") as out:
    print(json.dumps(sys.argv[1:]), file=out)
print("LOOKUP-DONE", file=sys.stderr, flush=True)
sys.exit(int(first))
""")
    stub.chmod(0o755)

    args = {"bash": ["--noprofile", "--norc"], "zsh": ["-f"], "fish": ["--no-config"]}[shell]
    env = {**os.environ, "HOME": str(tmp_path), "TERM": "xterm",
           "PATH": f"{tmp_path}:{os.environ['PATH']}"}
    with pexpect.spawn(shell, [*args, "-i"], cwd=str(tmp_path), env=env, encoding="utf-8", timeout=10) as term:
        term.sendline("source ./widget; printf '%s%s\\n' WIDGET- READY")
        term.expect_exact("WIDGET-READY\r\n")

        def explain():
            term.sendcontrol("x")
            term.sendcontrol("g")

        explain()  # empty buffer
        line = """printf '%s' "$HOME" | cat > marker"""
        term.send(line)
        term.send("\x1b[D")  # cursor just before the final r
        explain()
        term.expect_exact("LOOKUP-DONE")
        term.send("X")
        explain()
        term.expect_exact("LOOKUP-DONE")
        calls = [json.loads(row) for row in (tmp_path / "calls").read_text().splitlines()]
        assert calls == [["--explain", line], ["--explain", line[:-1] + "Xr"]]
        assert not (tmp_path / "marker").exists()
