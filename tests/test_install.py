"""Exercise the real installer offline, with tiny release files and no real model."""

import hashlib
import os
import subprocess
import sys
from pathlib import Path

import pytest


INSTALLER = Path(__file__).resolve().parents[1] / "scripts" / "install.sh"
MODEL = "lxask-test.gguf"
pytestmark = pytest.mark.skipif(sys.platform not in ("linux", "darwin"), reason="Unix installer")


@pytest.fixture
def release(tmp_path):
    folder = tmp_path / "release files"
    folder.mkdir()
    for name in (MODEL, "embed.gguf", "docs.sqlite"):
        (folder / name).write_bytes(name.encode())
    program = tmp_path / "local-program"
    program.write_text("#!/bin/sh\nexit 0\n")
    program.chmod(0o755)
    return folder


def manifest(release, *, omit=None, marker=" "):
    lines = []
    for path in sorted(release.iterdir()):
        if path.name not in (omit, "SHA256SUMS"):
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            lines.append(f"{digest} {marker}{path.name}\n")
    (release / "SHA256SUMS").write_text("".join(lines))


def install(release, *options, local_program=True, **env):
    home = release.parent
    program = ["--program", str(home / "local-program")] if local_program else []
    return subprocess.run(
        ["sh", str(INSTALLER), "--from", str(release), *program, "--no-serve", "--no-test", "--skip-memory-check", *options],
        env={"HOME": str(home), "LXASK_HOME": str(home / "data"), "LXASK_BIN": str(home / "bin"),
             "PATH": os.pathsep.join([str(home / "bin"), os.defpath]), **env},
        capture_output=True, text=True, timeout=20, start_new_session=True,
    )


@pytest.mark.parametrize("marker", [" ", "*"])
def test_offline_install_and_reinstall_with_only_cached_assets(release, marker):
    manifest(release, marker=marker)
    for _ in range(2):
        result = install(release)
        assert result.returncode == 0, result.stderr
    data = release.parent / "data"
    assert (data / "model.gguf").resolve() == data / "models" / MODEL
    assert (data / "docs.sqlite").read_bytes() == b"docs.sqlite"
    assert not (data / "secask-pack.json").exists()


@pytest.mark.parametrize("name", ["embed.gguf", "docs.sqlite"])
def test_unlisted_required_file_is_never_installed(release, name):
    manifest(release, omit=name)
    result = install(release)
    assert result.returncode != 0 and name in result.stderr
    assert not (release.parent / "bin" / "lxask").exists()
    assert not (release.parent / "data" / name).exists()


@pytest.mark.skipif(sys.platform != "linux", reason="release binaries are Linux only")
def test_release_program_requires_its_own_checksum(release):
    manifest(release)
    for variant in ("x86_64-v3", "x86_64", "aarch64-dotprod", "aarch64"):
        (release / f"lxask-{variant}").write_bytes((release.parent / "local-program").read_bytes())
    failed = install(release, local_program=False)
    assert failed.returncode != 0 and "no checksum for lxask-" in failed.stderr
    assert not (release.parent / "bin" / "lxask").exists()
    manifest(release, marker="*")
    result = install(release, local_program=False)
    assert result.returncode == 0, result.stderr


def test_damaged_download_leaves_installed_data_alone(release):
    manifest(release)
    data = release.parent / "data"
    data.mkdir()
    (data / "docs.sqlite").write_bytes(b"previous index")
    (release / "docs.sqlite").write_bytes(b"incomplete")
    assert install(release).returncode != 0
    assert (data / "docs.sqlite").read_bytes() == b"previous index"


def test_explain_only_and_conversion_to_full(release):
    data = release.parent / "data"
    for name in ("LICENSE", "NOTICE"):
        (release / name).write_text(name)
    manifest(release)
    (release / MODEL).unlink()
    (release / "embed.gguf").unlink()
    for _ in range(2):
        result = install(release, "--explain-only")
        assert result.returncode == 0, result.stderr
        assert (data / "install-profile").read_text().strip() == "explain-only"
        assert (data / "docs.sqlite").is_file() and (data / "NOTICE").is_file()
        assert not any(data.rglob("*.gguf")) and not (data / "settings").exists()
    for name in (MODEL, "embed.gguf"):
        (release / name).write_bytes(name.encode())
    (release / "docs.sqlite").unlink()  # full install must reuse the verified copy
    result = install(release, "--full")
    assert result.returncode == 0, result.stderr
    assert (data / "model.gguf").is_file()
    assert (data / "install-profile").read_text().strip() == "full"


def only_the_program(release):
    """A copy of the release that has nothing but its list: fetching anything else fails."""
    manifest(release)
    for name in (MODEL, "embed.gguf", "docs.sqlite"):
        (release / name).unlink()


@pytest.mark.parametrize("settings", [None, "# mine\nserver = 10.0.0.5:7871  # the big one\ntoken = abc\n"])
def test_a_remote_server_needs_only_the_program(release, settings):
    only_the_program(release)
    data = release.parent / "data"
    env = {"LXASK_SERVER": "10.0.0.5:7871"}
    if settings:
        data.mkdir()
        (data / "settings").write_text(settings)
        env = {}
    for _ in range(2):
        result = install(release, **env)
        assert result.returncode == 0, result.stderr
        assert "server at 10.0.0.5:7871, which must run the same version" in result.stdout
    assert (release.parent / "bin" / "lxask").is_file()
    assert {p.name for p in data.iterdir()} == {"lxask.previous"} | ({"settings"} if settings else set())
    if settings:
        assert (data / "settings").read_text() == settings


def test_a_remote_server_leaves_an_installed_model_alone(release):
    manifest(release)
    assert install(release).returncode == 0
    data = release.parent / "data"
    before = {p: p.read_bytes() for p in data.rglob("*") if p.is_file()}
    for name in (MODEL, "embed.gguf", "docs.sqlite"):
        (release / name).write_bytes(b"newer " + name.encode())
    manifest(release)
    result = install(release, LXASK_SERVER="10.0.0.5:7871")
    assert result.returncode == 0 and "left as they are" in result.stdout, result.stderr
    assert {p: p.read_bytes() for p in before} == before
    assert install(release, "--full", LXASK_SERVER="10.0.0.5:7871").returncode == 0
    assert (data / "model.gguf").read_bytes() == b"newer " + MODEL.encode()


def test_this_machine_as_the_server_keeps_its_model_up_to_date(release):
    manifest(release)
    assert install(release).returncode == 0
    (release / MODEL).write_bytes(b"new weights")
    manifest(release)
    assert install(release, LXASK_SERVER="127.0.0.1:7871").returncode == 0
    assert (release.parent / "data" / "model.gguf").read_bytes() == b"new weights"


def test_a_tunnel_to_a_server_needs_only_the_program(release):
    only_the_program(release)
    result = install(release, LXASK_SERVER="localhost:7871")
    assert result.returncode == 0, result.stderr


def test_program_only_says_how_to_name_the_server(release):
    only_the_program(release)
    result = install(release, "--program-only")
    assert result.returncode == 0, result.stderr
    assert "LXASK_SERVER=host:7871" in result.stdout and "--full" in result.stdout


def test_an_empty_server_setting_is_no_server(release):
    manifest(release)
    data = release.parent / "data"
    data.mkdir()
    (data / "settings").write_text("#server = 10.0.0.5:7871\nserver =\n")
    assert install(release).returncode == 0
    assert (data / "model.gguf").is_file()


def test_upgrade_keeps_user_owned_model_target(release):
    manifest(release)
    data = release.parent / "data"
    data.mkdir()
    shared = release.parent / "shared.gguf"
    shared.write_bytes((release / MODEL).read_bytes())
    (data / "model.gguf").symlink_to("../shared.gguf")
    result = install(release)
    assert result.returncode == 0, result.stderr
    assert shared.read_bytes() == (release / MODEL).read_bytes()
    assert (data / "model.gguf.previous").resolve() == shared
    assert (data / "model.gguf").resolve() == data / "models" / MODEL


def test_replaced_model_with_same_name_can_be_rolled_back(release):
    manifest(release)
    assert install(release).returncode == 0
    (release / MODEL).write_bytes(b"new weights")
    manifest(release)
    for _ in range(2):  # an unchanged reinstall must not overwrite the rollback copy
        result = install(release)
        assert result.returncode == 0, result.stderr
    data = release.parent / "data"
    assert (data / "model.gguf").read_bytes() == b"new weights"
    assert (data / "model.gguf.previous").read_bytes() == MODEL.encode()


def test_deduplicates_only_the_managed_legacy_model(release):
    manifest(release)
    data = release.parent / "data"
    legacy = data / "models" / "linu-test.gguf"
    legacy.parent.mkdir(parents=True)
    legacy.write_bytes((release / MODEL).read_bytes())
    (data / "model.gguf").symlink_to("models/linu-test.gguf")
    result = install(release)
    assert result.returncode == 0, result.stderr
    assert (data / "model.gguf").read_bytes() == MODEL.encode()
    assert not legacy.exists()
