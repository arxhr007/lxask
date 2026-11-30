import sqlite3
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))

import build_index as builder


def source(raw):
    pages = raw / "tldr" / "linux"
    pages.mkdir(parents=True)
    (pages / "pwd.md").write_text("# pwd\n\n> Print working directory.\n\n- Show the directory:\n\n`pwd`\n")


@pytest.mark.parametrize("options", [["--no-embeddings"], ["--catalog-only"]])
def test_no_source_docs_preserves_existing_index(tmp_path, monkeypatch, options):
    out = tmp_path / "docs.sqlite"
    out.write_bytes(b"previous index")
    monkeypatch.setattr(sys, "argv", ["build_index", "--out", str(out), "--raw", str(tmp_path / "absent"), *options])
    with pytest.raises(SystemExit, match="no command documentation"):
        builder.main()
    assert out.read_bytes() == b"previous index"


def test_full_index_only_published_after_catalogue_succeeds(tmp_path, monkeypatch):
    raw = tmp_path / "raw"
    source(raw)
    out = tmp_path / "docs.sqlite"
    out.write_bytes(b"previous index")
    monkeypatch.setattr(sys, "argv", ["build_index", "--raw", str(raw), "--out", str(out), "--no-embeddings"])

    def no_space(*args):
        raise OSError("out of space writing catalogue")

    with monkeypatch.context() as patch:
        patch.setattr(builder, "write_catalog", no_space)
        with pytest.raises(OSError, match="out of space"):
            builder.main()
    assert out.read_bytes() == b"previous index"
    assert not list(tmp_path.glob(".lxask-index-*"))

    builder.main()
    with sqlite3.connect(out) as db:
        assert db.execute("SELECT DISTINCT cmd FROM docs").fetchall() == [("pwd",)]
        assert db.execute("SELECT count(*) FROM programs").fetchone()[0] > 0
