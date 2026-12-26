"""Run client entry points against disposable user data and a local test daemon."""
import json
import os
import socket
import subprocess
import threading
from pathlib import Path

import pytest

# the version the program is built as, so a release does not have to edit this file
VERSION = next(line.split('"')[1] for line in (Path(__file__).parents[1] / "rust/Cargo.toml").read_text().splitlines()
               if line.startswith("version = "))


@pytest.fixture
def cli(tmp_path):
    binary = os.environ.get("LXASK_TEST_BINARY")
    if not binary:
        pytest.skip("requires LXASK_TEST_BINARY")
    env = {**os.environ, "LXASK_HOME": str(tmp_path), "XDG_RUNTIME_DIR": str(tmp_path),
           "LXASK_SERVE": "off", "LXASK_SERVER": "", "LXASK_UPDATE_CHECK": "off"}
    def run(*args, **overrides):
        return subprocess.run([binary, *args], env={**env, **overrides}, capture_output=True, text=True, timeout=10)
    return run


def test_client_owns_history_and_failed_edits_keep_it(tmp_path, cli):
    path = tmp_path / "lxask/lxask.sock"
    path.parent.mkdir()
    requests = []
    with socket.socket(socket.AF_UNIX) as server:
        server.bind(str(path))
        server.listen()
        def respond():
            for _ in range(6):
                conn, _ = server.accept()
                with conn, conn.makefile("rb") as f:
                    request = json.loads(f.readline())
                    requests.append(request)
                    q = request["question"]
                    if q == "which one":
                        reply = {"code": 3, "stderr": "Which file?"}
                    elif q == "unavailable":
                        reply = {"code": 1, "stderr": "model unavailable"}
                    else:
                        reply = {"code": 0, "question": q, "steps": [{"task": q, "command": "pwd"}],
                                 "stdout": "pwd", "model": "demo.gguf"}
                    conn.sendall(json.dumps(reply).encode() + b"\n")
        thread = threading.Thread(target=respond, daemon=True)
        thread.start()
        for text in ("private question one", "private question two"):
            assert cli(text, LXASK_HISTORY="off").returncode == 0
        assert not (tmp_path / "last.json").exists()
        assert not (tmp_path / "sessions").exists()
        for sid in ("one", "two"):
            assert cli("show files " + sid, LXASK_SESSION=sid).returncode == 0
        for edit, status in [("which one", 3), ("unavailable", 1)]:
            assert cli("--refine", edit, LXASK_SESSION="one").returncode == status
            assert json.loads((tmp_path / "sessions/named-one.json").read_text())["question"] == "show files one"
        thread.join(timeout=2)
    assert len(requests) == 6
    assert all(q["previous"]["question"] == "show files one" for q in requests[-2:])
    assert (tmp_path / "sessions/named-one.json").stat().st_mode & 0o077 == 0
    assert "ask a question" in cli("--refine", "larger", LXASK_SESSION="new").stderr
    assert "disabled" in cli("--refine", "larger", LXASK_HISTORY="off").stderr


def test_doctor_redacts_tokens_and_upgrade_keeps_profile(tmp_path, cli):
    (tmp_path / "docs.sqlite").write_bytes(b"not sqlite")
    (tmp_path / "install-profile").write_text("explain-only\n")
    doctor = cli("--doctor", LXASK_TOKEN="example-secret")
    assert doctor.returncode and "unreadable" in doctor.stdout
    assert "example-secret" not in doctor.stdout + doctor.stderr
    assert "--explain-only" in doctor.stderr
    assert "--full" in cli("list files").stderr
    curl = tmp_path / "curl"
    curl.write_text("#!/bin/sh\nwhile [ \"$1\" != -o ]; do shift; done\nprintf '%s\\n' 'echo \"$@\"' > \"$2\"\n")
    curl.chmod(0o755)
    upgraded = cli("--upgrade", PATH=str(tmp_path) + os.pathsep + os.environ["PATH"])
    assert upgraded.returncode == 0 and upgraded.stdout.strip() == "--explain-only"
    # another machine's server answers: install.sh decides, and installs only the program
    upgraded = cli("--upgrade", PATH=str(tmp_path) + os.pathsep + os.environ["PATH"], LXASK_SERVER="10.0.0.5:7871")
    assert upgraded.returncode == 0 and upgraded.stdout.strip() == ""
    (tmp_path / "install-profile").unlink()
    remote = cli("--doctor", LXASK_SERVER="10.0.0.5:7871", LXASK_TOKEN="example-secret")
    assert remote.returncode == 0 and "Install profile: program only" in remote.stdout


def test_bare_command_shows_welcome_for_each_profile(tmp_path, cli):
    full = cli()
    assert full.returncode == 0
    for text in (
        "| |_  ____ _ ___| | __",
        f"lxask {VERSION}",
        "Developer: arxhr007",
        "Private · offline · never runs commands",
        "Full install: ~1.1 GB disk · ~1.3 GB RAM while loaded",
        "Profile: full",
        'lxask \"find files bigger than 1GB\"',
        "lxask --explain",
        "lxask --refine",
        "lxask --doctor",
        "lxask --help",
    ):
        assert text in full.stdout
    assert not full.stderr

    (tmp_path / "install-profile").write_text("explain-only\n")
    explain_only = cli()
    assert explain_only.returncode == 0
    assert "Profile: explain-only" in explain_only.stdout
