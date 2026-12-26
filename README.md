<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <img src="docs/assets/logo.svg" width="120" alt="lxask logo">
  </picture>
</p>

<h1 align="center">lxask</h1>

<p align="center">
  <b>Forgot the command? Just ask.</b><br>
  A Linux command assistant that runs on your own machine:<br>
  no Ollama, no Docker, no root, no API key, no cloud, no account.<br>
  With an optional offline cybersecurity version — <b>lxask sec</b>, a curated 177-tool security catalogue, one <code>--install</code> away.
</p>

<p align="center">
  <a href="https://github.com/arxhr007/lxask/actions/workflows/test.yml"><img src="https://github.com/arxhr007/lxask/actions/workflows/test.yml/badge.svg" alt="tests"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-blue" alt="MIT licence"></a>
  <a href="docs/install.md#platforms"><img src="https://img.shields.io/badge/linux-x86__64%20%7C%20arm64-lightgrey" alt="Linux x86_64 and arm64"></a>
  <img src="https://img.shields.io/badge/after%20install-no%20network-brightgreen" alt="no network after installing">
  <img src="https://img.shields.io/badge/cybersecurity-lxask%20sec%20(opt--in)-red" alt="optional cybersecurity assistant: lxask sec">
  <a href="https://huggingface.co/arxhr007/lxask"><img src="https://img.shields.io/badge/%F0%9F%A4%97-model%20on%20Hugging%20Face-yellow" alt="model on Hugging Face"></a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2025?logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/llama.cpp-GGUF-black" alt="llama.cpp, GGUF">
  <img src="https://img.shields.io/badge/Qwen2.5--Coder-1.5B-orange" alt="Qwen2.5-Coder-1.5B">
  <img src="https://img.shields.io/badge/fine--tuning-LoRA%20%2B%20RL-blue" alt="fine-tuned with LoRA and reinforcement learning">
  <img src="https://img.shields.io/badge/SQLite-docs%20index-blue?logo=sqlite&logoColor=white" alt="SQLite documentation index">
  <img src="https://img.shields.io/badge/Python%203.12-build%20%26%20eval-yellow" alt="Python 3.12 for build and evaluation">
  <img src="https://img.shields.io/badge/benchmark-Docker%20%2B%20InterCode--ALFA-lightgrey?logo=docker&logoColor=white" alt="Docker and InterCode-ALFA benchmark">
</p>

<p align="center">
  <img src="docs/assets/demo.gif" width="760" alt="lxask answering everyday requests, keeping a restriction, and asking back on a vague one">
</p>

```
$ lxask "show disk usage of each folder here, biggest first"
$ du -h --max-depth=1 . | sort -hr
```

- 🔒 **Private and offline.** Everything runs locally on your CPU. Nothing you ask leaves your machine.
- ⚡ **Small and fast.** About 1 GB, no GPU needed; a few seconds per answer once loaded (the installer offers to keep it loaded).
- ✅ **Checks its own work.** Commands are checked against the man pages and tldr and parsed for shell syntax, then — where there is enough to go wrong — looked at once more against the docs they were written from. The checks flag undocumented parts and known mistakes; passing them does not prove a command will work or do what you meant ([what it can't tell you](docs/how-it-works.md#what-the-check-cannot-tell-you)).
- ⌨️ **Right on your prompt.** Type what you want, press **Ctrl+G**, and the line becomes the command.
- 💾 **Runs on very little RAM.** About 1.3 GB at its peak, measured while answering questions.
- 🛡️ **A cybersecurity version, if you want it.** `lxask sec` uses the same offline model. `lxask sec --install` adds about 310 KiB of tool documentation, not the tools themselves.

## Quick start

```sh
curl -fsSLO https://github.com/arxhr007/lxask/releases/latest/download/install.sh
sh install.sh                                   # about 1.1 GB, once; no root needed

lxask "find files bigger than 1GB in my home folder"
```

Run `lxask` on its own for a compact quick-start screen; `lxask --doctor` checks
the installed files and profile.

For cybersecurity work only, add the optional security catalogue (about 310 KiB;
everyone else needs nothing more):

```sh
lxask sec --install
lxask sec "scan my network for open ports"
```

With Nix instead: `nix run github:arxhr007/lxask -- "…"` tries it without installing
anything, `nix profile install github:arxhr007/lxask` installs it.

For Ctrl+G, add one line to `~/.bashrc` (or `zsh` in `~/.zshrc`):

```sh
eval "$(lxask --shell-init bash)"
```

For fish, add `lxask --shell-init fish | source` to `~/.config/fish/config.fish` instead.

64-bit Linux on x86_64 or ARM64 with glibc 2.28+: Debian, Ubuntu, Fedora, Arch,
openSUSE and most others, and a Raspberry Pi 4 or 5 with 2 GB or more
([which boards](docs/install.md#raspberry-pi-and-other-small-boards)). On a Mac it is
built from source ([macOS](docs/install.md#macos)); its answers are still Linux commands. More in
[docs/install.md](docs/install.md), including how to check the installer against the
release checksums first.

### Install by hand

`install.sh` only downloads files and puts them in place, so you can do the same yourself:

1. From the [latest release](https://github.com/arxhr007/lxask/releases/latest), download
   one program (`lxask-x86_64-v3` for x86 PCs since about 2015, `lxask-x86_64` for older
   ones, `lxask-aarch64-dotprod` for ARM64 with dot product such as the Pi 5, `lxask-aarch64`
   for other ARM64), plus `lxask-round4-Q4_K_M.gguf`,
   `restrict-round4.gguf`, `precision-round4.gguf`, `embed.gguf`, `docs.sqlite` and
   `SHA256SUMS`. Check them with `sha256sum -c --ignore-missing SHA256SUMS`.
2. Put the program on your PATH as `lxask`:

   ```sh
   install -D -m 755 lxask-x86_64-v3 ~/.local/bin/lxask
   ```

3. Put the rest in `~/.local/share/lxask/` under these names:

   ```sh
   mkdir -p ~/.local/share/lxask
   mv lxask-round4-Q4_K_M.gguf ~/.local/share/lxask/model.gguf
   mv restrict-round4.gguf     ~/.local/share/lxask/restrict.gguf
   mv precision-round4.gguf    ~/.local/share/lxask/precision.gguf
   mv embed.gguf docs.sqlite   ~/.local/share/lxask/
   echo "serve = auto" > ~/.local/share/lxask/settings   # optional: keeps it loaded, ~2 s answers
   ```

   SecAsk too? `secask-pack.json` is one more optional download into the same folder
   (or skip it and let `lxask sec --install` fetch it later).

Already downloaded the files? `sh install.sh --from DIR` does steps 2 and 3 from that
folder, without the network.

## SecAsk: cybersecurity version

`lxask sec` is an offline assistant for security tooling — scanning, web testing, password
auditing, reverse engineering, forensics, network analysis, wireless, OSINT. It answers
from its own curated documentation of 177 Kali/Parrot-era tools, detects which of them
your machine actually has, explains flags, and never runs anything.

The security knowledge is **not** part of lxask — not everyone installing a command
assistant wants security documentation along with it. It is a separate download, once,
for the people who do:

```sh
lxask sec --install      # downloads secask-pack.json, validates it, done
```

(Air-gapped? Copy the file over by any means and `lxask sec --install --from FILE` instead.)

```console
$ lxask sec "scan this network for open ports and identify running services"
nmap -sV -sC -oN scan.txt 192.168.1.0/24
  nmap — network exploration and port scanner
  -sV — probe open ports to determine service and version info
  -sC — run the default set of safe scripts
  -oN — write normal output to a file
note: only run this against systems you own or are authorized to test

$ lxask sec --list-tools --category forensics
$ lxask sec --explain "nmap -sS -sV"
$ lxask sec --tool hashcat
```

The full list: [docs/secask-tools.md](docs/secask-tools.md). See [secask/README.md](secask/README.md) for how it works and how the catalogue is written.

SecAsk checks the tools on your PATH before answering and gives that availability to the
model with the retrieved tool documentation. If its command needs a missing catalogue
tool, the answer names that requirement and the package command for your distribution.
It never installs or runs a tool.

## How good is it

On questions it was never trained on, lxask picks the right tool for **96-99%** of
everyday tasks. Run for real in a sandbox, **87%** of its commands for hand-written file
and text tasks work as they are (68.5% on a harder generated set). When it misses, it is
usually by a detail, a flag or a field number, which is why it explains every part and
flags what it can't confirm.

On the public [NL2SH-ALFA](https://huggingface.co/datasets/westenfelder/NL2SH-ALFA) test
(300 shell tasks run in Docker by the InterCode-ALFA harness), lxask solves **62%**
(95% CI 57-68%) against **54%** (CI 48-60%) for the untuned Qwen2.5-Coder-1.5B it was
trained from, given three worked examples (paired McNemar p = 0.003). Restricted to the
237 tasks with no overlap with its training sources: **61% vs 54%** (p = 0.02). The
benchmark authors publish 73% for GPT-4o, a hosted model; that number is theirs and was
not re-run here. The gain over the untuned model comes from fine-tuning, not from the
retrieval and retries around it, which change nothing on this set
([details](docs/accuracy.md#the-public-benchmark-nl2sh-alfa)).

Why this base model: newer small models were tested untuned on the same benchmark, with
the same three examples. Gemma 4 E2B solves **58%** (not a significant difference) but
needs about 2.6 times the memory and is almost twice as slow; Ternary Bonsai 2 9B
ties at **54%** but takes about 9 s per answer against 1 s on CPU; Qwen3.5-2B solves
**43%** and LFM2.5-1.2B **21%** ([the numbers](docs/accuracy.md#why-qwen25-coder-15b)).

We publish the misses too: [the mistakes from the examples run](docs/examples.md#where-it-slipped-same-run)
and [every measurement](docs/accuracy.md).

## What it was trained on

Qwen2.5-Coder-1.5B fine-tuned on tldr-pages, NL2Bash and questions and answers written by
language models (every command validated), then reinforcement learning on commands run in a
sandbox. The data: [docs/development.md](docs/development.md#training-data).

## Why lxask

| | lxask | hosted AI assistants | tldr | man |
|---|---|---|---|---|
| no network, account or API key | ✅ after installing* | ❌ | ✅ | ✅ |
| ask in plain words | ✅ | ✅ | ❌ look up by name | ❌ |
| checks its answer against the docs | ✅ flags what it can't confirm | not as a rule | (it is the docs) | (it is the docs) |
| keeps "without X", asks back on vague requests | ✅ | varies | ❌ | ❌ |
| runs commands for you | never | some can | no | no |
| local size | 1.1 GB disk, 1.3 GB memory at peak | none, or a large model | small | built in |

*Once a day it asks GitHub for the newest release tag, in the background — answers
themselves are always offline (`update_check = off` in the settings, or
LXASK_UPDATE_CHECK=off, stops it; `lxask --upgrade` installs a newer one).

It is a 1.5B-parameter model, not a giant hosted one: a fast, private first answer
for everyday Linux work, not a replacement for knowing your system.

## Compared with similar tools

| | runs offline after installing | needs an account or API key | checks its answer against the docs |
|---|---|---|---|
| **lxask** | ✅ | none | ✅, and says when it cannot confirm |
| [Ollama](https://ollama.com) and a prompt | ✅, after you install Ollama and pull a model | none | ❌ |
| [GitHub Copilot CLI](https://docs.github.com/en/copilot/using-github-copilot/using-github-copilot-in-the-command-line) | ❌, it is an online service | a GitHub account and a Copilot plan | ❌ |
| [aichat](https://github.com/sigoden/aichat) | only against a local server, such as Ollama | an API key for the cloud providers | ❌ |
| [shell-genie](https://github.com/dylanjcastillo/shell-genie) | ❌, it is an online service | an OpenAI key, or the author's own backend | ❌ |
| tldr, man | ✅ | none | it is the docs |

Ollama and aichat are general chat CLIs: you can ask either one for a command, but
neither is tuned for the job, knows your distribution or checks what it answers
against the manual. Copilot CLI and shell-genie send your question to a service.
lxask is a small model fine-tuned on this one task, keeps a "without X" restriction
you state, and asks back when a request is too vague to answer.

## More

- The model files are on Hugging Face: [arxhr007/lxask](https://huggingface.co/arxhr007/lxask) (the 986 MB chat model, the
  37 MB adapters, checksums and a model card). The installer downloads them for you;
  you only need that page to run the model in your own llama.cpp setup.
- Kept loaded between questions (the installer asks; on by default), answers take about
  2 s instead of about 7; it frees its memory after 30 idle minutes. `serve = off` in
  `~/.local/share/lxask/settings` turns that off.
- `lxask --bad "what was wrong"` saves a wrong answer on your machine; `lxask --share`
  turns it into a GitHub issue you can submit. Nothing is sent otherwise.
- `lxask --refine "only .log files"` revises the last request from this terminal. The revised request is printed above the answer.
- `sh install.sh --explain-only` installs the CLI and docs in about 84 MB on Linux. `lxask --doctor` checks the installation.
- `lxask --command-only "..."` prints just the command, for scripts.
- `lxask --explain "tar -xzvf logs.tar.gz"` explains a command you already have, part by
  part, from the man pages and tldr, and checks it; no model is loaded, so it is instant.
- One model for a homelab: `lxask --serve --listen 0.0.0.0:7871` on one machine, and
  every other machine or container needs only the program (`sh install.sh --program-only`,
  about 10 MB), with `LXASK_SERVER` and the token ([usage](docs/usage.md#one-model-for-several-machines-or-containers)).

| docs | |
|---|---|
| [Install](docs/install.md) | platforms, checksums, offline install, upgrade, uninstall |
| [Examples](docs/examples.md) | real answers, and the mistakes from the same run |
| [Usage](docs/usage.md) | reading an answer, options, Ctrl+G, the server, feedback |
| [Configuration](docs/configuration.md) | files and environment variables |
| [How it works](docs/how-it-works.md) | retrieval, the checks and retries, explanations |
| [Architecture](docs/architecture.md) | diagrams of the components and the build |
| [Accuracy and limits](docs/accuracy.md) | every measurement, where it goes wrong, speed |
| [Development](docs/development.md) | building, training data, measuring |

Found a wrong answer or a bug? [CONTRIBUTING.md](CONTRIBUTING.md) ·
Security: [SECURITY.md](SECURITY.md)

## Author and licence

Made by Aaron Thomas ([arxhr007](https://github.com/arxhr007), [website](https://arxhr007.github.io)).

Code: MIT ([LICENSE](LICENSE)).

Model weights: a fine-tune of Qwen2.5-Coder-1.5B-Instruct (Apache 2.0).

Training data: human-written tldr-pages (CC BY 4.0) and NL2Bash (GPL-3.0), plus questions and
answers written by language models. Evaluation: hand-written sets (46 execution tasks, 10 multi-part
requests, 70 everyday questions), human-written NL2Bash and tldr held-out pairs, and held-out parts of the
model-written data.

The weights, the training pipeline, the training data and the evaluation sets are all published.
The model-written data was kept out of the public repository when it first opened (2026-10-19) and
added on 2026-10-21, so the model can now be retrained and every number re-measured from a clone.
How it was made and filtered: [Development](docs/development.md).

Documentation index used for answers: tldr-pages (CC BY 4.0) and the man pages of an
Ubuntu installation, each under its own licence. Commands are also checked against the
man pages installed on your machine, where it has them.

Details for each part: [NOTICE](NOTICE).
