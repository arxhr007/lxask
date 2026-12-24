# Accuracy and limits

This page separates execution tests, which run commands in a sandbox as an
unprivileged user, from lighter checks such as choosing the right program.
They measure different things: a documented command can still answer the wrong
question. The speed measurements below name the version and setup used; they
are not a latency guarantee for the current release.

## Held-out numbers

| test | n | result |
|---|---|---|
| **command run in a sandbox does the job**, hand-written tasks | 46 | **87%** |
| **command run in a sandbox does the job**, generated file and text tasks † | 200 | **70%** |
| command run in a sandbox does the job, fields, flags, paths and restrictions † | 98 | 80% |
| strict execution, the shipped precision adapter | 160 | **73.8%** (baseline: 35.0%) |
| right program, everyday questions (hand-written) | 150 | 96-99% |
| right program, NL2Bash questions † | 150 | 94% |
| right program, tldr examples † | 150 | 77% |
| multi-part requests: parts handled | 288 | 91-100% |
| restriction kept ("without lsof") † | 40 | 90% |
| restriction kept, programs never ruled out in training | 79 | 76% |
| vague proxy request asked back, clear one answered in the right form † | 24 | 96% |
| past mistakes that must not come back | 8 | 8 of 8 |

† Measured on 1.5.21 with the shipped adapters and the second look on; the other rows are
from earlier versions. On the same questions and scoring, 1.5.20 gets 68% on the 200
sandbox tasks (three fewer, which can be chance), 72% on the 98, 91% on NL2Bash, 73% on
tldr, 90% on restrictions and 79% on proxies. The repairs added in 1.5.21 were written
from misses on the 98 tasks, so that row flatters them. The NL2Bash figure was 80% before
its lists of accepted programs were corrected (some held `-P)` for `pwd -P`, or left out
`gunzip` beside `gzip -d`); nearly all of that rise is the scoring, not the answers.

The sandbox rows are the real measure: each task builds a few files, runs
lxask's command on them as `nobody` with no network, and checks the result. To
pass, the command must exit cleanly, leave files alone when the task only asks
a question, and use nothing the task ruled out — "looks right" does not count.
"Right program" rows are the lighter check: the command uses a program a
correct answer would use, whatever the options.

How each set is made and scored: [development.md](development.md#measuring-it).
The precision-adapter row is the headline of the routing design: tasks built to
punish near-misses — wrong filenames, missing quotes, wrong flags, files
touched that should be left alone — more than doubled strict execution success
over the base pipeline (35.0% → 73.8%).

### Paired execution run on release 1.5.15

On the 46 hand-written file and text tasks, verification on and off both solved
**41/46**. No task changed from wrong to right or right to wrong. The five misses
were `no-tail`, `no-find`, `no-rm`, `no-wc-words` and `concatenate`. Commands were
generated with the installed Linux x86-64-v3 release and its shipped assets, then
scored in a network-disabled Python 3.12 Debian container. The [paired task records](benchmarks/verifier-1.5.15.json) include both commands, verdicts, timings and asset hashes.

| Verifier | Warm median | Warm p95 | Fresh process startup | Peak RSS |
|---|---:|---:|---:|---:|
| off | 4.43 s | 9.24 s | 7.80 s | 1,372,800 KiB |
| on | 8.48 s | 17.87 s | 6.64 s | 1,385,372 KiB |

One batch per setting, four threads on a Ryzen 9 270 under Ubuntu WSL2. Startup
times measure an empty batch in a new process with OS file caches available.
Other development jobs shared the machine. These figures describe this run;
the 46 tasks do not establish the effect on harder or multi-step requests.

Run `scripts/verifier_comparison.py generate` on an installed release to collect
per-task predictions, timings and machine details. The Release execution benchmarks
workflow scores each variant with the existing strict harness and uploads the
paired transitions, failures, raw predictions, and refinement outcomes.

### The second look

The execution benchmarks above predate the second look added in 1.5.9. They do
not establish an accuracy gain from verification. In its development evaluation,
13 of 241 generated steps across 210 questions were marked (5.4% of steps);
manual inspection judged roughly a third of those marks useful. That run preceded
the final rule that skips simple commands, so it is not a measured flag rate for
the shipped skip rule.

A mark rate is not an error rate or a correction rate. The same model can approve
a wrong answer, doubt a correct one, or produce a worse retry. Skipping simple
commands also leaves wrong one-option answers unchecked. The cost depends on how
many commands earn a look and how many retries occur; on a 31-question
development set it measured roughly +65-75% total time, about twice the median
answer (~3s vs ~6.5s). The earlier estimate of about 15% average overhead was
not an end-to-end measurement or an upper bound.

## The public benchmark: NL2SH-ALFA

The sets above are lxask's own. For a number that can be checked against other
tools, the model was also run on the public
[NL2SH-ALFA](https://huggingface.co/datasets/westenfelder/NL2SH-ALFA) test set (300
shell tasks) through the InterCode-ALFA harness (`icalfa` 0.3.6): each answer is run
in a Docker container and counts as solved only when the harness gives it a reward
of exactly 1. The harness's embedding judge decides (threshold 0.75, a local
embedding model; nothing hosted).

Answers come from the real pipeline (retrieval, checks, retries, the 0.8 adapter) and,
for comparison, from the untuned Qwen2.5-Coder-1.5B the model was trained from (the stock
Q4_K_M build), greedy, with no retrieval and no checks. The untuned model is run three
ways, because how it is asked changes its score a lot:

- **base, raw**: a plain instruction, and only code fences stripped from its reply. This
  was the baseline first published here (31%). It was handicapped: 199 of its 300 replies
  were wrapped in backticks or started with `$ `, which fail when run, and 169 of those
  scored 0 for that reason alone.
- **base, cleaned**: the same replies with the backticks and `$ ` removed.
- **base, three examples**: the plain instruction plus three worked examples (none from
  the test set) and "no backticks, no `$`". This is the strongest baseline and the one the
  README compares against.

| variant | solved | 95% CI (Wilson) |
|---|---|---|
| **lxask** | **187/300 (62%)** | 57-68% |
| untuned base, three examples | 162/300 (54%) | 48-60% |
| untuned base, cleaned | 153/300 (51%) | 45-57% |
| untuned base, raw (the handicapped first run) | 92/300 (31%) | 26-36% |
| the test set's own reference commands (harness sanity check) | 299/300 (99.7%) | |
| lxask, first answer kept (no retries) | 187/300 (62%) | 57-68% |
| lxask, without retrieved notes | 186/300 (62%) | 56-67% |

Paired, against the strongest baseline (three examples), lxask solves 46 tasks the base
model misses and misses 21 the base solves (exact McNemar, two-sided p = 0.003). Against
the cleaned base: 54 vs 20 (p = 1e-4).

63 of the 300 tasks overlap lxask's training sources (19 share the request text, 61
share a command). On the 237 that do not:

| variant | solved |
|---|---|
| **lxask** | **145/237 (61%, CI 55-67%)** |
| untuned base, three examples | 128/237 (54%, CI 48-60%) |
| untuned base, cleaned | 118/237 (50%, CI 44-56%) |

(Against the three-example base: 34 tasks lxask only, 17 base only; p = 0.024.) On the 63
overlapping tasks lxask solves 42 (67%) against 34 (54%) for the three-example base.

The advantage holds at every difficulty in the set's own field, 100 tasks each —
and it grows as tasks get harder:

| difficulty | lxask | base, three examples | base, cleaned |
|---|---|---|---|
| 0 (easiest) | 75% | 69% | 66% |
| 1 | 64% | 54% | 51% |
| 2 | 48% | 39% | 36% |

Reading the comparison precisely: the paired test is the sound one (the same
tasks, answered two ways — p = 0.003), while the unpaired confidence intervals
overlap. On this particular set the retries and retrieved notes measure
neutral — the gain lives in the fine-tuned weights and adapters themselves,
which is the more durable place for it. 30 of the 1,800 scored answers (4 to 6
per variant, none of them the reference rows) got 0 from an embedding-judge
context error, spread evenly across variants; the reference commands scoring
299/300 is what says the harness itself is sound.

*Note.* An earlier revision of this page compared against the raw baseline
(31%), whose replies failed on formatting — code fences and `$ ` prompts the
harness cannot run — rather than content. The raw row is kept in the table for
the record; the comparison now uses the properly cleaned and prompted
baselines.

Numbers from other tools on this set are not directly comparable. whatisit-nl2sh
self-reports 0.62 for its tuned 1.5B and 0.54 for the untuned one, and
barbarabhb/nl2sh-qwen25-coder-1.5b-GGUF self-reports 0.657; both used their own answer
protocol (one reports `max_tokens=64`). The untuned model scoring 0.54 there and 0.54
here with three examples is consistent. The benchmark authors publish 0.73 for GPT-4o, a
hosted model; that number is theirs and was not re-run here.

To reproduce: `scripts/nl2sh_alfa_answers.py` makes the answers (variants `lxask`,
`no_retry`, `no_rag`, `base`, `base_fewshot`), `scripts/nl2sh_alfa_score.py` scores them
with `icalfa` 0.3.6 (Docker, plus an Ollama server with `mxbai-embed-large`), and
`scripts/nl2sh_alfa_stats.py` prints the tables above.

## Why Qwen2.5-Coder-1.5B

Newer small models come out often, so the base model was tested against them, all
untuned, on the same NL2SH-ALFA test (300 tasks, the same harness and judge), asked the
same way as the strongest baseline above: the plain instruction plus three worked
examples. All are 4-bit (Q4_K_M) builds except Bonsai, which is ternary (its PQ2_0 file).
Qwen3.5 was asked in its non-thinking mode, the way lxask would ask it. These were
scored on 2026-11-21 and 22, and the Qwen2.5-Coder answers were scored again with them:
the same answers as above got 164 that time against 162 then, so the table compares
like with like.

| untuned model | solved (three examples) | vs Qwen2.5-Coder, paired | on the 237 tasks outside its training sources | file |
|---|---|---|---|---|
| Gemma 4 E2B | 175/300 (58.3%) | +34 / -23, p = 0.19 | 137 (57.8%) | 3.1 GB |
| **Qwen2.5-Coder-1.5B** | **164/300 (54.7%)** | | **129 (54.4%)** | **1.1 GB** |
| Ternary Bonsai 2 9B | 163/300 (54.3%) | +33 / -34, p = 1.0 | 130 (54.9%) | 2.4 GB |
| Qwen3.5-2B | 130/300 (43.3%) | +23 / -57, p < 0.001 | 104 (43.9%) | 1.3 GB |
| LFM2.5-1.2B | 63/300 (21.0%) | +8 / -109, p < 0.001 | 56 (23.6%) | 0.7 GB |

("+34 / -23": tasks the other model solves and Qwen2.5-Coder misses, and the reverse;
exact McNemar, two-sided.) Only Gemma 4 E2B scores higher, by 11 tasks out of 300, and
that difference is not significant. Bonsai 2 9B ties.

Speed and memory on the CPU lxask is measured on (Ryzen 9 270, 8 threads, no GPU), 20 of
the test requests, the same three-example prompt:

| untuned model | per answer (mean) | peak memory (resident) | loading, files cached |
|---|---|---|---|
| **Qwen2.5-Coder-1.5B** | **1.0 s** | **1264 MiB** | **about 6 s** |
| LFM2.5-1.2B | 1.6 s | 840 MiB | not measured |
| Gemma 4 E2B | 1.8 s | 3354 MiB | 16-20 s |
| Qwen3.5-2B | 2.5 s | 1480 MiB | not measured |
| Ternary Bonsai 2 9B | about 9 s | 2819 MiB | 20-45 s |

Bonsai runs only on PrismML's own llama.cpp build (its llama-server, with its prompt cache
off), so its row is from that program; the others are from llama.cpp through
llama-cpp-python.

So: Gemma 4 E2B may be slightly better, but needs about 2.6 times the memory and takes
almost twice as long; Bonsai 2 9B is as good, but about 9 times slower and needs a
separate build of llama.cpp; Qwen3.5-2B and LFM2.5-1.2B solve fewer tasks (LFM's licence
also limits commercial use). lxask's own model is Qwen2.5-Coder-1.5B after fine-tuning,
which is what lifts it from 54-55% to 62%; a fine-tuned Gemma 4 E2B has not been tried.

Without the examples (plain instruction, backticks and `$ ` removed from the reply),
Bonsai solves 174, Gemma 170, Qwen2.5-Coder 153, Qwen3.5 114 and LFM 69: the newer models
follow the plain instruction's format better. That matters less for lxask: its prompt
carries the retrieved notes, and fine-tuning teaches its model to reply with a bare
command.

## Known limits

A small model has edges, and lxask is built around knowing where they are:

- **Details.** The wrong field in `awk '{print $3}'`, `sort -u` where duplicates
  were wanted, `uniq -u` for `uniq -d`. Most failed sandbox tasks are like this —
  the precision adapter exists to push on exactly this class.
- **Placeholders.** A path from the documentation (`path/to/directory`) can stay in
  the command instead of the one you named.
- **Invented subcommands.** Subcommands are checked for `systemctl` and its kin
  only; elsewhere an invented one (`apt-config set`) can pass unmarked.
- **Judgement.** "Which files are safe to remove" gets commands for looking, not the
  judgement.
- **Heavy one-liners.** Time-windowed aggregation over quoted CSV and similar are
  beyond a model this size.
- **Vague requests.** Asking back covers proxies and requests that name nothing
  ("restart it"); other vague requests still get a guess.
- **Explanations.** Programs without a man page on the reference install are checked
  by name only, and their options are not explained.

Commands are printed for you to read and run — lxask never executes them
itself.

## Platforms

Tuned and tested on Debian and Ubuntu. On other distributions most commands are the
same (find, grep, awk, tar, ssh, systemctl, ip, ss), and package commands adapt: see
[configuration.md](configuration.md#package-managers). Other distribution-specific
advice may still lean Debian, for example `ufw` where `firewalld` runs. No numbers
have been measured on Fedora or Arch yet.

## Speed

Measured with the release program (version 0.6; the adapter added in 0.8 costs
about 2% more time) on a Ryzen 9 270 laptop CPU, in a 2 GB container, median of
five everyday questions, including loading (when not served), retrieval, checks
and explanations:

| | time |
|---|---|
| one question with `lxask --serve` running | 2.0 s |
| one question, `lxask "..."` (loads the model each time) | 6.6 s |
| multi-part request (median of ten), not served | 15.6 s |

A multi-part request costs one model call per part plus one for the split, and up to
two more per part when a check objects. Peak memory while answering is about 1.3 GB
(resident, measured in the container); a slower or older CPU takes several times as
long.

### Where the time goes

Most of an answer is the model reading its prompt, not writing the reply and not
searching. `LXASK_TIMING=1` prints the split (with a server, on the server's stderr:
`LXASK_TIMING=1 lxask --serve`). On the laptop above, for "count the lines
in notes.txt", served (version 1.4.0):

| | tokens | time |
|---|---|---|
| reading the prompt (the notes retrieval found, about 170 tokens) | 174 | 1.4 s |
| writing the reply | 10 | 0.4 s |
| retrieval (the encoder and the search) | | 0.1 s |

With `--no-rag` there are no notes, so only the question is read (the rest of the prompt
is kept from the last answer): 13 tokens, 0.4 s, and 0.7 s for the whole model call. A
question that needs a retry reads a longer prompt twice. Reading a prompt is
compute-bound, so a CPU gains most from instructions the build can use.

### Raspberry Pi

Reported by a user on a Compute Module 5 (Cortex-A76, 4 cores), version 1.2.0 as
installed, and the same program built for that CPU (`-C target-cpu=native`):

| | installed build | built for the CPU |
|---|---|---|
| one question, model kept loaded | 16.5 s | 7.0 s |
| one question, loading each time | 22.6 s | 13.2 s |
| `--no-rag`, kept loaded | 3.0 s | 1.7 s |
| `--no-rag`, loading each time | 8.7 s | 7.8 s |
| peak memory | 1.3 GB | 1.5 GB |

The installed `lxask-aarch64` is built for plain ARMv8, without the dot-product
instructions the A76 has. `lxask-aarch64-dotprod` is built for ARMv8.2 with them, and
`install.sh` picks it where `/proc/cpuinfo` lists `asimddp`. Its speed on a real device is
not measured yet.

## Draft first

Not released yet, and only partly measured: 552 of 923 test questions have been answered,
by a build from before the quoting and date repairs. All against 1.5.21:

| | 1.5.21 | draft first |
|---|---:|---:|
| time per answer, 32 questions, mean | 4.84 s | 3.38 s |
| time per answer, 32 questions, median | 4.26 s | 2.46 s |
| sandbox tasks right, first set, scored so far | 125 of 164 | 126 of 164 |
| sandbox tasks right, second set, scored so far | 77 of 90 | 77 of 90 |

So it is faster, and about as accurate as far as it has been scored. 46 sandbox answers
that differ from 1.5.21's are not scored yet, and rare commands are not evaluated at all.

The second look is off because the model's own confidence did better at finding wrong
answers: of the 28 answers it was least sure of, 17 were wrong; of 28 the second look
marked, 9 were.
