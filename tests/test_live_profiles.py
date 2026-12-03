"""Optional smoke checks with the real release assets (LXASK_TEST_ASSETS)."""
import hashlib
import os
from pathlib import Path
import subprocess

import pytest


@pytest.fixture
def install_env(tmp_path):
    if not os.environ.get("LXASK_TEST_ASSETS") or not os.environ.get("LXASK_TEST_BINARY"):
        pytest.skip("requires a release index, model and built CLI")
    src = Path(os.environ["LXASK_TEST_ASSETS"])
    binary = os.environ["LXASK_TEST_BINARY"]
    env = {**os.environ, "LXASK_HOME": str(tmp_path / "data"), "LXASK_BIN": str(tmp_path / "bin"),
           "XDG_RUNTIME_DIR": str(tmp_path / "run"), "HOME": str(tmp_path),
           "LXASK_UPDATE_CHECK": "off", "LXASK_SERVER": ""}
    return src, binary, env


def test_minimal_release_install_explains_without_weights(tmp_path, install_env):
    src, binary, env = install_env
    release = tmp_path / "release"
    release.mkdir()
    sums = []
    for name in ("docs.sqlite", "LICENSE", "NOTICE"):
        source = src / name
        (release / name).symlink_to(source)
        with source.open("rb") as stream:
            sums.append(f"{hashlib.file_digest(stream, 'sha256').hexdigest()}  {name}\n")
    (release / "SHA256SUMS").write_text("".join(sums))
    installer = Path(__file__).resolve().parents[1] / "scripts/install.sh"
    result = subprocess.run(["sh", installer, "--program", binary, "--explain-only", "--from", release],
                            env=env, capture_output=True, text=True, timeout=60, start_new_session=True)
    assert result.returncode == 0, result.stderr
    assert "du -sh ." in result.stdout
    assert not list(Path(env["LXASK_HOME"]).rglob("*.gguf"))
    doctor = subprocess.run([Path(env["LXASK_BIN"]) / "lxask", "--doctor"], env=env, capture_output=True, text=True)
    assert doctor.returncode == 0 and "explain-only" in doctor.stdout


def test_shared_demo_daemon_creates_no_history(install_env):
    src, binary, env = install_env
    env.update(LXASK_MODEL=str(src / "model.gguf"), LXASK_INDEX=str(src / "docs.sqlite"),
               LXASK_ADAPTER=str(src / "restrict.gguf"), LXASK_PRECISION=str(src / "precision.gguf"),
               LXASK_EMBED_MODEL=str(src / "embed.gguf"), LXASK_SESSION="demo", LXASK_HISTORY="off", LXASK_SERVE="auto")
    questions = ["count the lines in alpha-demo.txt", "list the files in beta-demo"]
    try:
        for question in questions:
            result = subprocess.run([binary, "--", question], env=env, capture_output=True, text=True, timeout=180)
            assert result.returncode == 0 and result.stdout.strip(), result.stderr
        root = Path(env["LXASK_HOME"])
        assert not any((root / name).exists() for name in ("last.json", "sessions", "feedback.jsonl"))
        for file in root.rglob("*"):
            if file.is_file():
                assert all(q.encode() not in file.read_bytes() for q in questions)
    finally:
        subprocess.run([binary, "--stop"], env=env, capture_output=True, timeout=15)
