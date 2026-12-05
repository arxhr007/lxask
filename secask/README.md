# SecAsk — the cybersecurity assistant

SecAsk is lxask's offline cybersecurity assistant: `lxask sec` answers questions about
security tooling — scanning, web testing, password auditing, reverse engineering,
forensics, network analysis, wireless, exploitation research, OSINT — from a local,
curated documentation base. Nothing is executed, nothing is sent anywhere.

```sh
lxask sec "scan this network for open ports and identify running services"
lxask sec "extract DNS queries from this PCAP"
lxask sec --explain "nmap -sS -sV"
lxask sec --tool nmap
lxask sec --list-tools --category forensics
```

## How it works

- The **catalogue** (`tools/*.json`) is an optional download, not part of lxask:
  `lxask sec --install` fetches secask-pack.json (scripts/secask_pack.py regenerates it
  from this directory, and releases carry it as an asset). Everything else in lxask sec
  prints the install hint until it is there.
- On first use, lxask builds `~/.local/share/lxask/secask.sqlite` from it: FTS5 full-text
  tables, embeddings for semantic search, and the validation catalogue. Rebuild with
  `lxask sec --rebuild`; it also rebuilds itself when the catalogue changes.
- Answers come from lxask's model with the **security adapter** (`security.gguf`) when it
  is installed, falling back to the base model otherwise. Retrieval, validation,
  constraint checking and explanation are the same machinery lxask uses, running against
  the secask index — never the lxask docs index, and the two never mix.
- Tool preflight: the distribution and tools on PATH are detected before generation.
  Retrieved tool documentation says whether each relevant tool is available, so the
  model can choose a suitable installed tool. A selected missing tool appears in a
  `requirements:` block with the install command for your distribution; SecAsk never
  installs or runs it.

Safety: commands are printed, never executed. Tools in intrusive categories (scanning,
password attacks, exploitation, wireless) come with an authorization reminder. Test only
systems you own or are authorized to test.

## The catalogue schema

One JSON file per category in `tools/`, plus `workflows.json`. A tool record:

```json
{
  "name": "nmap",                  // display name
  "binary": "nmap",                // executable name, unique across the catalogue
  "category": "recon",             // recon|web|password|reversing|forensics|network|wireless|exploit|osint|support
  "prior": 1.0,                    // commonness 0..1: how much to prefer it in retrieval
  "description": "…",
  "packages": {"debian": "nmap", "arch": "nmap", "fedora": "nmap"},
  "args": [
    {"flags": ["-p", "--ports"], "takes_arg": true, "text": "what the manual says it does"}
  ],
  "subcommands": ["dir", "dns"],   // verb-style tools (gobuster); usually omit
  "examples": [
    {"title": "scan a network for open ports", "cmd": "nmap -sV 192.168.1.0/24", "notes": "optional"}
  ],
  "inputs": "…", "outputs": "…",
  "dependencies": ["libpcap"],
  "errors": [{"error": "exact error text", "solution": "what to do"}],
  "related": ["masscan"],
  "refs": ["https://authoritative-documentation-url"]
}
```

`workflows.json` holds curated multi-tool recipes (`steps`: command + purpose), retrieved
when a question matches their goal.

## Authoring rules

- **Flags and descriptions come from the tool's own man page, `--help` output or official
  documentation only.** Never invent an option. When uncertain, leave it out: an absent
  flag is a smaller lie than an invented one.
- `takes_arg` decides whether the validator treats the next word as the flag's value —
  get it right or validation produces noise.
- Examples must be real, correct invocations; annotate prerequisites in `notes`.
- Bare words in `args[].flags` (no leading `-`) register as subcommands, for tools whose
  interface is verb-style.
- `support` category: the general-purpose tools that appear in security pipelines
  (grep, strings, file, …), so validation understands complete commands.
- Kali and Parrot share Debian package names: the `debian` key covers them.

## Adding a tool

1. Add its record to the right `tools/<category>.json` (or a new file — every JSON file
   in the directory is embedded).
2. Keep the invariants the crate tests enforce: unique binary, non-empty description,
   package names, at least one example, text on every flag.
3. `cargo test -p lxask-sec` validates the catalogue.
4. The next `lxask sec` run rebuilds the index automatically.

## Updating documentation online

Not in this version: the catalogue in the repository is the only source, and the offline
index never needs the internet. The schema leaves room for an importer later.
