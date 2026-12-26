# Usage

```sh
lxask "what you want to do"
```

Say what you want, the way you would ask a colleague. Name the files, sizes, ages
and ports you mean: lxask checks that they appear in the command.

## Welcome screen

Run `lxask` with no arguments for a compact local quick-start screen. It shows the
version, install profile, full-install requirements (about 1.1 GB disk and 1.3 GB
RAM while loaded), and the most useful commands. It does not load the model, start
a server, check for updates, or inspect your machine. Use `lxask --doctor` for the
full local-installation check.

## Reading an answer

```
$ lxask "delete all .tmp files in this folder"
$ find . -name '*.tmp' -exec rm {} \;
  find  Find files or directories under a directory tree, recursively
    -name  Base of file name (the path with the leading directories removed) matches shell pattern pattern
    -exec  Execute command; true if 0 status is returned
  rm    Remove files or directories
  warning: deletes every file the find expression matches
```

- The line starting with `$` is the command. lxask never runs it.
- Below it, each program and option, as the documentation describes it. Where the
  documentation says nothing, nothing is printed: an explanation can be incomplete,
  but it is not invented.
- `warning:` marks commands that delete, overwrite or reformat.
- `unverified:` marks what lxask could not confirm. Treat that command with more care:

```
$ top -b -n 1 -l 1 -o %MEM | grep -v top
  unverified: top: -l is not a documented option
  closest documented example: ps --sort size
```

Common `unverified` lines:

| line | means |
|---|---|
| `top: -l is not a documented option` | the option is not in the program's manual |
| `ls: --zero is not in this machine's manual (another version of ls has it)` | your installed version does not have the option |
| `systemctl: inspect is not a documented command` | no such subcommand in the manual |
| `findmnt: --types needs a value and has none` | the option takes a value, and the command ends there |
| `sh -c: [[ ]] is bash syntax; ...` | the script uses bash syntax but runs in `sh` |
| `foo: not a known Linux command` | no manual or tldr page knows the program |
| `pbcopy: not a Linux command` | a macOS or BSD command |
| `the request says '.log'; the command does not have it` | a detail you named is missing |
| `the request says without lsof; the command uses it` | lxask withheld the command because it used a program you ruled out |
| `the model was unsure of this answer` | it is the best of several, but the model doubted each: in tests more than half of such answers were wrong |
| `the second look judges this answer wrong: ...` | the model, asked again with the documentation, doubts the answer does what you asked (only with `verify = on`) |

lxask has already tried up to three more answers before showing one with such a line
([how it chooses](how-it-works.md#draft-first)).

No `unverified:` line means the programs and options are real and the line can run,
not that it does what you meant: read it before you run it
([what the check cannot tell you](how-it-works.md#what-the-check-cannot-tell-you)).

## Requests with several parts

```
$ lxask "find the busiest process, see what files it has open, and stop it gracefully"
1. Find the process with the highest reported CPU usage
   $ ps -eo pid,comm,%cpu --sort=-%cpu | head -n 2
   ...
2. List the files open by the selected process
   $ lsof -p PID
   ...
3. Send SIGTERM to the selected process
   $ kill -TERM PID
```

Each part becomes its own step, answered on its own. Words in capitals like `PID`
are for you to fill in from the step before. A `note:` at the end says if something
you asked for is in none of the commands.

## Refine the last answer

```sh
lxask "find files larger than 100 MB in ~/Downloads"
lxask --refine "only .zip files, newest first"
lxask --refine "make that 250 MB"
```

Each edit uses this terminal's previous successful ordinary request and answer.
Read the revised request above the result to check the scope. If lxask asks for
clarification, retry `--refine` with a more specific edit. A fresh ordinary
question starts a new turn. A remote client keeps its own turn locally.

Session records are owner-readable files under `$LXASK_HOME/sessions`. Remove this
directory to clear them. Scripts without a terminal can set `LXASK_SESSION` to a
unique name (letters, digits, underscores or hyphens). Set `LXASK_HISTORY=off`
or `history = off` in settings to disable saving answers and refinement.

## Ruling a program out

Say "without X", "don't use X", "instead of X" or "X isn't installed":

```
$ lxask "which process listens on port 8080, without lsof"
$ ss -ltnp 'sport = :8080'
```

These requests, and requests about proxies, are answered with a version of the
model trained for them ([how it works](how-it-works.md#restrictions)).

If the model keeps reaching for the program you ruled out, lxask makes it write something
else and says so:

```
unverified: lxask was kept from using sort here: check that this does what you asked
```

## When lxask asks back

A request too vague for one command gets a question instead of a guess, and exit
status 3:

```
$ lxask "add a proxy"
"add a proxy" can mean several things. Which one? Ask again naming it, e.g.:
  this shell session  lxask "set an http proxy for this shell session"
  the whole system    lxask "set an http proxy system-wide for all users"
  Git                 lxask "set a proxy for git"
  APT                 lxask "set a proxy for apt"
  ...
```

This covers proxies, and requests that name nothing (`lxask "restart it"`).

## Explaining a command you already have

Found a command in a script, a README or an old answer? `--explain` takes it apart
from the same documentation and runs the same checks as an answer, without loading
the model, so it prints in a fraction of a second:

```
$ lxask --explain "find . -name '*.tmp' -delete"
$ find . -name '*.tmp' -delete
  find  Find files or directories under a directory tree, recursively
    -name    Base of file name (the path with the leading directories removed) matches shell pattern pattern
    -delete  Delete files or directories; true if removal succeeded
  warning: deletes every file the find expression matches

$ lxask --explain "top -b -n 1 -l 1"
$ top -b -n 1 -l 1
  unverified: top: -l is not a documented option
  top  Display dynamic real-time information about running processes
    -b  Starts top in Batch mode, which could be useful for sending output from top to other programs or to a file
    -n  Specifies the maximum number of iterations, or frames, top should produce before ending
```

Quote the command, so the shell passes pipes, `*` and quotes through to lxask
untouched. Nothing is run. As with answers, an option the documentation says nothing
about gets no line rather than an invented one, and `unverified:` marks what the
manual does not know.

With the shell integration below, you can also explain a command while editing it.
For example, type `du -sh . | sort -h` at the prompt, press **Ctrl+X**, then **Ctrl+G**.
The explanation appears above the prompt. You can continue editing at the same
cursor position. This shortcut uses the documentation index and works without a model.

## Straight into your prompt (Ctrl+G)

Add one line to your shell's startup file:

```sh
eval "$(lxask --shell-init bash)"     # in ~/.bashrc
eval "$(lxask --shell-init zsh)"      # or in ~/.zshrc
lxask --shell-init fish | source      # or in ~/.config/fish/config.fish
```

Then type what you want to do at the prompt, as plain words, and press **Ctrl+G**:

```
$ count the lines in data.txt          <- you type this, then Ctrl+G
$ wc -l data.txt                       <- the line is now the command
```

A single-line command replaces the request and waits for you to edit or run it. If it
has a `warning:`, the warning is printed above the prompt: read it before you press
Enter. For an unverified detail, a multi-line command, or several steps, the widget
displays the full answer above the prompt and keeps your original input.
For example, if step two needs a PID from step one, read the first result before
choosing a value for the next command. A clarification also keeps the input.

With `lxask --serve` running, Ctrl+G answers in a few seconds. To use another key,
bind the widget yourself: `bind -x '"\C-x\C-l": __lxask_widget'` (bash),
`bindkey '^X^L' __lxask_widget` (zsh) or `bind \cx\cl __lxask_widget` (fish).

## Keep the model loaded

Most of an answer's time on a CPU goes into loading the model. The installer asks
whether to keep lxask loaded between questions (recommended, and the default):

- **On (`serve = auto`):** your first question starts lxask in the background and is
  answered by it; later questions take about 2 s instead of about 7
  ([accuracy.md](accuracy.md#speed)). It holds about 1.3 GB of memory while loaded and
  stops itself after 30 minutes without a question (`idle = 10` in the settings for 10,
  `idle = 0` for never), so the next question starts it again.
- **Off (`serve = off`):** every question loads the model and frees it after.

Change it in `~/.local/share/lxask/settings`, or for one shell with `LXASK_SERVE=auto`
or `off`. Only one copy is ever started: questions asked while it is starting wait
for it.

By hand, whatever the setting:

```sh
lxask --serve &        # loads once, then waits; stops after 30 minutes without a question
lxask "show disk usage of each folder here"
lxask --stop
```

Every `lxask` call uses a running server when it can, and answers the same way. It
listens on a socket only your user can open (`$XDG_RUNTIME_DIR/lxask/`, else
`~/.local/share/lxask/run/`). `--idle MINUTES` changes the timeout for this server (0:
never stop); `idle = MINUTES` in the settings changes it for every server
([configuration.md](configuration.md#settings)).

To start it with your session, a systemd user unit:

```ini
# ~/.config/systemd/user/lxask.service, then: systemctl --user enable --now lxask
[Service]
ExecStart=%h/.local/bin/lxask --serve --idle 0
```

## One model for several machines or containers

Install lxask fully on one machine and let it answer the others over the network; each
of them needs only the `lxask` program (about 10 MB), no model and no index.

On the machine with the model:

```sh
lxask --serve --listen 0.0.0.0:7871
# lxask: ready, answering on ... and on 0.0.0.0:7871 (clients need the token, from ~/.local/share/lxask/token)
```

The first `--listen` makes a random token in `~/.local/share/lxask/token`, readable by
your user only (or set your own with `LXASK_TOKEN`). Every request from the network must
carry it. A server that listens never stops when idle, unless `--idle` is given; stop it
on that machine with `lxask --stop` (it cannot be stopped over the network).

On each other machine or container, install only the program:

```sh
curl -fsSLO https://github.com/arxhr007/lxask/releases/latest/download/install.sh
sh install.sh --program-only
```

and tell it which server to ask:

```sh
export LXASK_SERVER=192.168.1.10:7871
export LXASK_TOKEN=<the token>
lxask "show disk usage of each folder here"
```

or once, in `~/.local/share/lxask/settings`:

```
server = 192.168.1.10:7871
token = <the token>
```

Questions, Ctrl+G and `--explain` all go to the server and come back exactly as a local
install would print them. The token is sent in the clear, like the questions and
answers, so keep the port on a network you trust (a LAN, a VPN such as WireGuard, or an
SSH tunnel), and do not expose it to the internet.

Both ends must run the same lxask version. `lxask --upgrade` on a machine with a server
configured downloads only the program; a model or index already there stays as it is
([install.md](install.md#only-the-program)). Upgrade the server too.

A systemd unit for it:

```ini
# ~/.config/systemd/user/lxask.service, then: systemctl --user enable --now lxask
[Service]
ExecStart=%h/.local/bin/lxask --serve --listen 0.0.0.0:7871
```

## When an answer is wrong

```sh
lxask --bad                                       # the last answer was wrong
lxask --bad "should list directories only: ls -d */"   # with a note (quote * and ?)
```

The last answer is kept in `~/.local/share/lxask/last.json`; `--bad` adds it, with
your note, to `feedback.jsonl` beside it. Nothing leaves your machine by itself.

To send reports to lxask's developers:

```sh
lxask --share          # the last report
lxask --share 3        # the last three (up to 10)
```

This prints exactly what would be sent (your question, lxask's commands, your note,
the lxask version and model file) and a link to a new GitHub issue filled in with it.
Open the link, remove anything private (the issue is public), and submit. lxask itself
sends nothing; a GitHub account is needed to submit.

Without a link: open an issue with the "Bad answer" template on
[GitHub](https://github.com/arxhr007/lxask/issues/new/choose).

## Options

| option | does |
|---|---|
| `--refine EDIT` | revise the last answer in this terminal |
| `--doctor` | check install profile, local assets, and configured server mode |
| `--no-explain` | print only the commands |
| `--command-only` | print only the command line (steps joined by `&&`), commented out (`# `) when it has an `unverified:`, a `warning:`, a `note:` or a step with no command; notes on stderr |
| `--explain COMMAND` | explain and check a command you already have, below |
| `--shell-init bash\|zsh\|fish` | print the Ctrl+G key binding, above |
| `--no-retry` | keep the first answer even if the checks object (faster) |
| `--no-verify` | skip the [second look](how-it-works.md#the-second-look), where `verify = on` added it |
| `--no-rag` | answer without the documentation notes |
| `--show-context` | print the notes the model was given, to stderr |
| `--threads N` | CPU threads for reading prompts and generating replies (default: one per core; half the CPUs on a machine with hyperthreads, and in an x86 virtual machine) |
| `--model FILE` | another model (answers without the adapter) |
| `--index FILE` | another documentation index |
| `--serve`, `--idle MIN`, `--stop` | the server, above |
| `--listen HOST:PORT` | with `--serve`: answer other machines too, above |
| `--bad [NOTE]` | report the last answer |
| `--share [N]` | the last N reports and a link to send them as a GitHub issue |
| `--about` | who made lxask, and its links |
| `--version`, `--help` | |

## About lxask

```
$ lxask "who made you?"
lxask 1.0.0: an offline Linux command assistant.
Made by Aaron Thomas (arxhr007).

  project  https://github.com/arxhr007/lxask
  GitHub   https://github.com/arxhr007
  website  https://arxhr007.github.io
...
```

`lxask --about` prints the same. Questions about lxask itself ("who made you", "who
created lxask", "what are you") get this answer instead of a command, without the
model; a Linux question that only sounds similar ("who created this file") is
answered as usual.

## Exit status

| status | means |
|---|---|
| 0 | an answer was printed (check it for `unverified:` lines) |
| 1 | an error, said on stderr |
| 2 | a usage error, or no model found |
| 3 | lxask asked back instead of answering |

## In scripts

```sh
cmd=$(lxask --command-only "count the lines in data.txt")
echo "$cmd"      # read it before you run it
```

A command lxask could not fully check, or one that deletes or overwrites, comes out
starting with `# `, so running it as it is does nothing.
