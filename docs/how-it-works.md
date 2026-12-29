# How it works

The same flow as diagrams, with the components and the build: [architecture.md](architecture.md).

```
question -> split into tasks -> for each task: retrieve -> draft without the notes -> check
                                sure of it? keep it
                                otherwise: answer from the notes -> check
                                (another try if a check objects, or the model doubts it)
                                -> explain -> warn
```

Everything runs locally: a 1.5B-parameter language model and a small encoder through
llama.cpp, and a SQLite index of documentation. The program is written in Rust.

## 1. Split

A request with several parts ("find the busiest process, see its open files, stop
it") is turned into separate tasks by one model call. Short single questions skip
this. Each part is searched and answered on its own, because a long request searched
as a whole brings back notes about the wrong commands.

If the split loses a detail that decides which files are meant (an extension, a
size, an age), it is tried again.

## 2. Retrieve

Each task is embedded with bge-small (37 MB) and matched against about 38,000
entries: the examples and summaries of [tldr-pages](https://github.com/tldr-pages/tldr),
plus a summary for each command only a man page documents.
The search first picks the four commands the task is most likely about, favouring
common ones over obscure tools unless a tool is named, then takes their closest
examples. These are the notes the model may answer from. Without the encoder, the search
falls back to keywords (BM25).

## 3. Answer

A fine-tuned Qwen2.5-Coder-1.5B, quantized to 4 bits, writes one command line for
the task, and nothing else.

### Draft first

Reading the notes is most of the time an answer takes, and for common commands the
model does not need them. So it first writes a draft without them. The draft is kept if
nothing in the check below objects to it and the model was sure of every word: its least
probable token had a probability of 0.4 or more when the search came up with the same
program, or 0.8 when it did not (the model is weakest on rare commands, and there the
notes know better). A draft that falls below 0.4 is dropped at that word, not written out.

Otherwise the model reads the notes and answers from them. If it is still unsure of the
answer as a whole, it writes up to three more from the same notes and the one it was
surest of is kept. An answer it stays unsure of is shown as `unverified: the model was
unsure of this answer`. These limits were chosen on training tasks; what they do to speed and
accuracy is in [accuracy.md](accuracy.md#draft-first).

## 4. Check

The command is checked without running it:

- **Against the documentation.** The program exists, every option is documented for
  it and gets its value when it needs one (`findmnt --types` alone does not), the
  subcommand after `systemctl` and its kin is real, the line parses as shell, the
  script in `sh -c '...'` is checked the same way (and has no bash-only `[[ ]]`), and
  it is not a macOS or BSD form (`top -l`, `sed -i ''`, `pbcopy`).

  The index holds the man pages of the Ubuntu machine it was built on, and yours may
  have other versions. So where your machine has the program's man page installed
  (sections 1 and 8), that page decides its options instead: an option only a newer
  version has is flagged (`not in this machine's manual (another version of ls has
  it)`), one only your version has passes, and a program the index never saw (from a
  package its machine did not have) is known. Each page is read with `groff` (or `mandoc`) the first time a
  command uses it, which adds about 70 ms per program; a running server keeps them. A
  machine without man pages (most containers) is checked against the index alone.
  `LXASK_LOCAL_MAN=off` turns this off.
- **Against the task.** The paths, extensions, sizes, ages, counts and ports the task
  names must appear in the command, in any form a command can write them: 30 days
  is `-mtime +30`, `-mmin +43200` or `--since '30 days ago'`.
- **Against known slips.** `grep` on a directory without `-r`, a reboot for "shut
  down", `pip list` for the system's packages, `$HOME/...` when the request never
  mentioned home, a command that deletes for a request that only asks to look, byte
  counts for a request that wants human-readable sizes.

When a check objects, or no command came back, the model gets up to two more tries
(sampled, so they differ), and the answer with the fewest objections is kept. What
still fails is shown as `unverified:`.

For requests such as “without find”, a single-step answer uses the original
wording. Each part of a multi-step answer inherits the excluded programs.
For word counts, final lines, recursive file listings and single-file removal,
the model can see a worked example using an allowed alternative and different operands.
If a candidate fails a check, its retry sees the command and the reason. A
candidate that uses an excluded program is withheld even with `--no-retry`.
If every candidate uses one, [one more is written without it](#restrictions); if that
one is not harmless either, the step shows the reason and has no command.

Slips with exactly one right fix are repaired instead: `head -n 1` after `ps` (that
is only the header) becomes `head -n 2`; `grep` on a directory gets `-r`; a bare
crontab line is installed with `crontab`; a command that always needs root gets
`sudo`; another distribution's package listing or search becomes this machine's;
`find -printf '%s ...'` for human-readable sizes gets `| numfmt --field=1 --to=iec`;
`! -name '.*'` for "excluding hidden files", which still looks inside `~/.cache`,
becomes `! -path '*/.*'`. The small print of text commands is covered too: a pattern
like `[0-9]+` gets `grep -E`, "in any case" gets `-i`, "exactly once" gets `uniq -u`,
`comm` gets sorted input, "the first 5 characters" is `cut -c1-5`, a file name with spaces
is quoted, and "in place" gets `sed -i` (never when the request says to keep the file).

So are commands that do something close to the request. "How many lines in each .log file"
gets `grep -c` where `| wc -l` would add them up, "how many files contain" and "which files
contain" get `grep -l`, `docs/*` for "under docs" becomes `grep -r ... docs`, `cut -f 3,1`
(which prints 1 and then 3) becomes `awk`, joining files one after the other is `cat` and
not `paste`, "answer same or different" gets exactly that, and "show me the result" leaves
the file alone. `sort f > f`, which empties `f` before reading it, goes through a temporary
file. None of these brings in a program the request rules out.

Quotes that stop the shell from expanding something are changed: `zip -x '*$(date +%F)*'`
gets double quotes, as do `'$HOME/logs'` and `"~/logs"` (written `"$HOME/logs"`), and
`mv 'camera/*.jpg' picked/` loses them. Text that a program evaluates itself
(`awk '{print $NF}'`, `sh -c '...'`, an alias) stays as it is. "today" and "yesterday" used
as a word (`grep today app.log`, `-name '*yesterday*'`) become the date, written
2026-01-31: if your logs write dates another way, change the format. A request to leave out
today's files gets another try when nothing in the command looks at a date.

### The second look

Off by default since 1.6.0. How sure the model was while writing points at wrong answers
better than asking it afterwards did, and costs nothing
([accuracy.md](accuracy.md#draft-first)). `verify = on` in the settings or `LXASK_VERIFY=on`
brings it back, on top of the above.

A command no check objects to that has several programs, several options, compound shell
syntax, or a program the request rules out is then looked at once more by the model. The
task, the command, the retrieved notes and what each option used is documented to do go
back in, and the model answers "ok" or "wrong". A "wrong" gets one more answer with the
objection named, and the look at that is the last one; an unchanged retry keeps the doubt.
An answer still doubted is shown as `unverified: the second look judges this answer wrong:
...`. The look can miss a wrong command and doubt a right one: a doubt to weigh, not a
verdict.

### What the check cannot tell you

A command can pass every check and still not do what you asked: each option is real,
but not the right one (`sort | uniq -c` counts lines when you wanted words), or a
pipeline is valid but takes the wrong column. The checks catch commands that cannot
work, not ones that work differently from what you meant. The model being unsure is a
hint of those, but it is also sometimes sure and wrong. How often the command does the job is what the sandbox numbers in [accuracy.md](accuracy.md)
measure. And where a subcommand has no man page in the index (`docker run`,
`kubectl get`), the options after it are not checked at all. So read a command
before you run it, also one with no `unverified:` line.

### Restrictions

"Without lsof", "don't use sudo", "instead of curl", "netstat isn't installed": a
command that runs a ruled-out program is an objection, judged on what it actually
runs (`sudo lsof`, `xargs grep`, `find -exec rm`), not on the words ("without
deleting" rules out nothing). Documentation notes about that program are kept out of
the prompt.

When every try still runs the program, one last answer is written with its name barred:
where the model starts to write it, it is taken back and has to write something else. In
a sandbox about half of those answers were right, so one is always marked `unverified:`,
and one that needs root or carries a warning is not shown at all.

Such requests, and requests about proxies, are answered with a small LoRA adapter
(37 MB) applied on top of the model. It was trained on these requests and keeps
restrictions much better (80% against 60%), but it is worse on everyday questions,
so it only gets these. `LXASK_ADAPTER=off` turns it off.

Every other request gets a second adapter, the precision adapter (another 37 MB),
trained on tasks that punish near-misses: wrong filenames, missing quotes, the
wrong flag or an extra file touched. On commands actually run in a sandbox it
lifts the strict success rate from 35% to 74%.
`LXASK_PRECISION=off` turns it off.

### Asking back

Some requests mean different commands in different contexts. For those ("add a
proxy" with no word on where), lxask asks which one is meant instead of guessing. A
request that only points at something ("restart it") gets a question too.

Naming the tool is enough: setting a proxy for apt, dnf, pip, npm, git, Docker, the whole
system or this shell is answered from a short list of known commands, without the model.
Each keeps that setting in its own place, and the model mixed them up.

## 5. Explain

Each program and option in the command is looked up in the tldr summaries and the
man pages, your machine's own first. Where the documentation says nothing, nothing is
printed.

## 6. Warn

Commands that delete, overwrite or reformat carry a `warning:` saying what kind of
command it is:

- deleting: `rm -r`, `rm` with a wildcard, `find -delete`, `xargs rm`, `rsync --delete`
- rewriting every file a `find`, `xargs` or loop is given: `-exec sed -i`, `truncate`,
  `sh -c '... >> "$1"'`, `tee -a $(find ...)`
- writing over a file while reading it: `sort f > f`, `tr a b < f > f`, `cat f | tee f`
- never stopping: `cat /dev/urandom > f`, `dd if=/dev/zero of=f` without `count=`
- disks and volumes: `dd` to a device, `mkfs`, `shred`, `wipefs`, `cryptsetup luksFormat`,
  `zfs destroy`, `lvremove`
- uncommitted or pushed work: `git reset --hard`, `git checkout .`, `git stash clear`,
  `git push --force`
- data elsewhere: `docker system prune`, `docker volume rm`, `kubectl delete --all`,
  `dropdb`, `DROP TABLE`
- losing access: `iptables -F`, `ufw reset`, `ip link set ... down`, shutting down

On the prompt (Ctrl+G), the command still replaces what you typed, with the warning
printed above it; `--command-only` prints it commented out. The
warning does not say whether the command's filter is right; you check that.

## Where the model came from

The base model was fine-tuned on about 39,000 examples, from tldr-pages, NL2Bash
and generated requests checked by the same validator. It then had a round of
reinforcement learning on commands that were actually run in a sandbox, rewarded
when they produced the right result.
