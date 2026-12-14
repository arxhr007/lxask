"""Drive the installed binding in a PTY and capture the real editor buffer."""
import os
import shutil
import subprocess

import pytest


@pytest.mark.parametrize("shell", ["bash", "zsh", "fish"])
def test_widget_keeps_input_for_review(tmp_path, shell):
    pexpect = pytest.importorskip("pexpect")
    binary = os.environ.get("LXASK_TEST_BINARY")
    if not binary or not shutil.which(shell):
        pytest.skip("requires LXASK_TEST_BINARY and the shell")
    init = subprocess.check_output([binary, "--shell-init", shell], text=True)
    # Stub the inference result only. The real shell sources the shipping widget.
    stub = tmp_path / "lxask"
    stub.write_text("""#!/bin/sh
test "$1" = --widget && test "$2" = -- || exit 2
case "$3" in
  clean) echo 'touch GENERATED' ;;
  warning) echo 'warning: test' >&2; echo 'touch WARNED' ;;
  unverified) echo 'unverified: test' >&2 ;;
  clarify) echo 'Which one?' >&2; exit 3 ;;
  steps) echo '2. use PID from step one' >&2 ;;
esac
""")
    stub.chmod(0o755)
    if shell == "bash":
        hook = """PS1='READY> '
capture() { printf '%s' "$READLINE_LINE" > buffer; READLINE_LINE=''; READLINE_POINT=0; }
bind -x '"\\C-t": capture'
"""
        args = ["--noprofile", "--norc", "-i"]
    elif shell == "zsh":
        hook = """PROMPT='READY> '
capture() { print -rn -- "$BUFFER" > buffer; BUFFER=''; zle reset-prompt; }
zle -N capture
bindkey '^T' capture
"""
        args = ["-f", "-i"]
    else:
        hook = """function fish_prompt; printf 'READY> '; end
function capture; commandline > buffer; commandline -r ''; end
bind \\ct capture
"""
        args = ["--no-config", "-i"]
    setup = tmp_path / "widget"
    setup.write_text(init + "\n" + hook)
    env = {**os.environ, "HOME": str(tmp_path), "TERM": "xterm", "PATH": f"{tmp_path}:{os.environ['PATH']}"}
    with pexpect.spawn(shell, args, cwd=str(tmp_path), env=env, encoding="utf-8", timeout=10) as child:
        child.sendline("source ./widget")
        child.expect_exact("READY> ")
        # a command with only a warning fills the line (the warning is printed above);
        # an unverified one, a question back or several steps keep the request
        for request, expected in [("clean", "touch GENERATED"), ("warning", "touch WARNED"),
                                  ("unverified", "unverified"), ("clarify", "clarify"), ("steps", "steps")]:
            child.send(request)
            child.sendcontrol("g")
            child.expect_exact("lxask: " + request)
            child.sendcontrol("t")
            # The capture binding clears the input. Queue a shell command to synchronize.
            child.sendline("echo SYNC-$((2+2))" if shell != "fish" else "echo SYNC-(math 2+2)")
            child.expect_exact("SYNC-4")
            assert (tmp_path / "buffer").read_text().rstrip("\n") == expected
            assert not (tmp_path / "GENERATED").exists()
            assert not (tmp_path / "WARNED").exists()
