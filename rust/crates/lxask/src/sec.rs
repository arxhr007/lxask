//! `lxask sec` — SecAsk: the offline cybersecurity assistant. Its own catalogue, its own
//! index, its own adapter; the same model machinery, retrieval, validation and rendering
//! as lxask. Never executes anything.

use std::cell::RefCell;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::OnceLock;

use lxask_core::answer::{self, Step};
use lxask_core::prompt::{Doc, Message};
use lxask_core::retrieve::{Embed, Retriever, N_COMMANDS, OTHER_EXAMPLES, TOP_EXAMPLES};
use lxask_core::validate::{load_catalog, uses, Catalog};
use lxask_core::Error;
use lxask_llm::{Embedder, Llm};
use lxask_sec::catalogue::{Catalogue, Tool};
use lxask_sec::detect::{self, Environment};
use lxask_sec::db;

use crate::config;
use crate::feedback;
use crate::server;
use crate::staging::replace_file;

const USAGE: &str = "usage: lxask sec [-h] [--explain COMMAND ...] [--tool TOOL] [--list-tools] [--category CATEGORY] [--installed] [--missing] \
[--install] [--rebuild] [--no-rag] [--no-explain] [--command-only] [--no-retry] [--threads THREADS] [question ...]";

const HELP: &str = "\
Ask how to do something with security tools: scanning, analysis, forensics, reversing,
OSINT. Prints commands; never runs them. Works offline from its own documentation base.

positional arguments:
  question           what you want to do

options:
  -h, --help         show this help message and exit
  --explain COMMAND  explain a command's parts from the security tool documentation
                     (lxask sec --explain \"nmap -sS -sV\"); no model is loaded
  --tool TOOL        show a tool's record: what it is, how to install it, key flags, examples
  --list-tools       list every tool in the knowledge base with availability
  --category CAT     list the tools of one category (recon, web, password, reversing,
                     forensics, network, wireless, exploit, osint, support)
  --installed        with --list-tools/--category: only tools found on this machine
  --missing          with --list-tools/--category: only tools not found on this machine
  --install          download the security tool knowledge (secask-pack.json); needed once
                     before anything else works. --install --from FILE uses a local file
  --rebuild          rebuild the security documentation index from the installed catalogue
  --batch            answer JSON lines of questions from stdin, for evaluation
  --no-rag           answer without retrieved notes
  --no-explain       print the commands without what each part does
  --command-only     print only the command, steps joined by &&; notes go to stderr
  --no-retry         keep the first answer even when the checks object to it (faster)
  --threads THREADS  CPU threads (default: half the logical cores)

Commands are checked against the installed security documentation; what cannot be
confirmed is said so. Test only systems you own or are authorized to test.";

struct SecArgs {
    question: Vec<String>,
    explain: Vec<String>,
    tool: Option<String>,
    list_tools: bool,
    category: Option<String>,
    installed_only: bool,
    missing_only: bool,
    rebuild: bool,
    install: bool,
    from: Option<String>,
    batch: bool,
    no_rag: bool,
    no_explain: bool,
    command_only: bool,
    no_retry: bool,
    threads: Option<i32>,
}

impl Default for SecArgs {
    fn default() -> SecArgs {
        SecArgs {
            question: Vec::new(), explain: Vec::new(), tool: None, list_tools: false, category: None,
            installed_only: false, missing_only: false, rebuild: false, install: false, from: None, batch: false,
            no_rag: false, no_explain: false, command_only: false, no_retry: false, threads: None,
        }
    }
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("{USAGE}\nlxask sec: error: {message}");
    ExitCode::from(2)
}

enum Parsed {
    Run(SecArgs),
    Exit(ExitCode),
}

fn parse(argv: &[String]) -> Parsed {
    let mut args = SecArgs::default();
    let mut items = argv.iter().peekable();
    let mut positional: Vec<String> = Vec::new();
    while let Some(arg) = items.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if arg.starts_with("--") => (name, Some(value.to_string())),
            _ => (arg.as_str(), None),
        };
        macro_rules! value {
            ($label:expr) => {
                match inline.clone().or_else(|| items.next().cloned()) {
                    Some(value) => value,
                    None => return Parsed::Exit(usage_error(&format!("argument {}: expected one argument", $label))),
                }
            };
        }
        match name {
            "-h" | "--help" => return Parsed::Exit(help()),
            "--explain" => {
                args.explain.push(value!("--explain"));
                positional.extend(items.by_ref().cloned());
                args.question.extend(positional.split_off(0));
                return finish_explain(args);
            }
            "--tool" => args.tool = Some(value!("--tool")),
            "--list-tools" => args.list_tools = true,
            "--category" => args.category = Some(value!("--category")),
            "--installed" => args.installed_only = true,
            "--missing" => args.missing_only = true,
            "--rebuild" => args.rebuild = true,
            "--install" => args.install = true,
            "--from" => args.from = Some(value!("--from")),
            "--batch" => args.batch = true,
            "--no-rag" => args.no_rag = true,
            "--no-explain" => args.no_explain = true,
            "--command-only" => args.command_only = true,
            "--no-retry" => args.no_retry = true,
            "--threads" => {
                match value!("--threads").parse::<i32>() {
                    Ok(n) if n > 0 => args.threads = Some(n),
                    _ => return Parsed::Exit(usage_error("--threads takes a positive number")),
                }
            }
            other if other.starts_with('-') && other.len() > 1 => {
                return Parsed::Exit(usage_error(&format!("unrecognized argument: {other}")));
            }
            _ => positional.push(arg.clone()),
        }
    }
    args.question = positional;
    Parsed::Run(args)
}

/// `--explain` eats the rest of the line as the command, like lxask's own --explain.
fn finish_explain(mut args: SecArgs) -> Parsed {
    if !args.question.is_empty() {
        let rest = std::mem::take(&mut args.question);
        let mut command = args.explain.pop().unwrap_or_default();
        command = format!("{command} {}", rest.join(" "));
        args.explain = vec![command.trim().to_string()];
    }
    Parsed::Run(args)
}

fn help() -> ExitCode {
    println!("{USAGE}\n\n{HELP}");
    ExitCode::SUCCESS
}

/// The entry point from main.rs: `lxask sec` with the arguments after `sec`.
pub fn run(argv: &[String]) -> ExitCode {
    let args = match parse(argv) {
        Parsed::Run(args) => args,
        Parsed::Exit(code) => return code,
    };
    if args.install {
        return install_pack(args.from.as_deref());
    }
    if args.rebuild {
        return rebuild_index();
    }
    if args.list_tools || args.category.is_some() {
        return list_tools(&args);
    }
    if let Some(name) = args.tool.as_deref() {
        return show_tool(name);
    }
    if !args.explain.is_empty() {
        return explain_command(&args.explain.join(" "));
    }
    if args.batch {
        return batch(&args);
    }
    ask(&args)
}

/// The installed catalogue, parsed once. None when the pack was never downloaded.
fn catalogue() -> Option<&'static Catalogue> {
    static CATALOGUE: OnceLock<Option<Catalogue>> = OnceLock::new();
    CATALOGUE.get_or_init(|| Catalogue::load_pack_file(&config::sec_pack_path()).ok()).as_ref()
}

/// Where the pack comes from: the newest release's asset, then the repository itself.
const PACK_URLS: &[&str] = &[
    "https://github.com/arxhr007/lxask/releases/latest/download/secask-pack.json",
    "https://raw.githubusercontent.com/arxhr007/lxask/main/secask/secask-pack.json",
];

/// `lxask sec --install`: fetch the security tool knowledge, validate it, move it into
/// place. The only part of lxask sec that ever touches the network, and only when asked.
fn install_pack(from: Option<&str>) -> ExitCode {
    let dest = config::sec_pack_path();
    let result = replace_file(&dest, |tmp| {
        match from {
            Some(path) => {
                std::fs::copy(path, tmp).map_err(|e| format!("cannot copy {path}: {e}"))?;
            }
            None if !download_pack(tmp) => return Err("download failed; check the network or use --install --from FILE".into()),
            None => {}
        }
        let catalogue = Catalogue::load_pack_file(tmp)?;
        if catalogue.tools.len() < 60 {
            return Err(format!("invalid catalogue: only {} tools inside", catalogue.tools.len()).into());
        }
        Ok(catalogue)
    });
    match result {
        Ok(catalogue) => {
            println!("installed {} ({} tools, {} workflows)", dest.display(), catalogue.tools.len(), catalogue.workflows.len());
            println!("ask away, e.g. lxask sec \"scan my network for open ports\" — the first question builds the index");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("lxask sec: did not install {}: {error}", dest.display());
            ExitCode::from(1)
        }
    }
}

/// curl, then wget, trying each source in order. True when something landed in `dest`.
fn download_pack(dest: &Path) -> bool {
    for url in PACK_URLS {
        eprintln!("lxask sec: downloading {url}");
        let curled = std::process::Command::new("curl")
            .args(["-fSL", "--connect-timeout", "15", "-o"])
            .arg(dest)
            .arg(url)
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
        if curled {
            return true;
        }
        let wgetted = std::process::Command::new("wget")
            .args(["-q", "-O"])
            .arg(dest)
            .arg(url)
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
        if wgetted {
            return true;
        }
    }
    false
}

/// `lxask sec --batch`: {"q": ...} lines on stdin, {"q", "command"} lines on stdout, for
/// evaluation scripts (evalsets/secask.jsonl). Nothing is executed.
fn batch(args: &SecArgs) -> ExitCode {
    use std::io::BufRead;
    let index = match ensure_index() {
        Ok(index) => index,
        Err(error) => {
            eprintln!("lxask sec: {error}");
            return ExitCode::from(1);
        }
    };
    let model = args_model();
    let mut loaded = match SecLoaded::load(&index, &model, args.threads) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprintln!("lxask sec: {error}");
            return ExitCode::from(1);
        }
    };
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { continue };
        if line.trim().is_empty() {
            continue;
        }
        let question = serde_json::from_str::<serde_json::Value>(&line)
            .ok()
            .and_then(|v| v.get("q").or_else(|| v.get("question")).and_then(|q| q.as_str()).map(str::to_string))
            .unwrap_or_else(|| line.trim().to_string());
        let steps = loaded.answer(&question, !args.no_rag, !args.no_retry).unwrap_or_default();
        let commands: Vec<&str> = steps.iter().map(|s| s.command.as_str()).filter(|c| !c.is_empty()).collect();
        println!("{}", serde_json::json!({"q": question, "command": commands.first().copied().unwrap_or(""), "commands": commands}));
        let _ = stdout.lock().flush();
    }
    ExitCode::SUCCESS
}

/// Build or rebuild secask.sqlite. Embedding makes retrieval semantic; without the encoder
/// (unlikely: it ships with lxask) the index falls back to full-text search.
fn ensure_index() -> Result<PathBuf, Error> {
    let Some(catalogue) = catalogue() else {
        return Err("the security tool knowledge is not installed — it is an optional download: lxask sec --install".into());
    };
    let path = config::sec_index_path();
    if !db::needs_build(&path, catalogue.hash()) {
        return Ok(path);
    }
    eprintln!("lxask sec: building the security documentation index (first use only)");
    build_index(&path, catalogue)?;
    Ok(path)
}

fn rebuild_index() -> ExitCode {
    let Some(catalogue) = catalogue() else {
        eprintln!("lxask sec: nothing to rebuild from — install the catalogue first: lxask sec --install");
        return ExitCode::from(2);
    };
    let path = config::sec_index_path();
    match build_index(&path, catalogue) {
        Ok(()) => {
            println!("rebuilt {}", path.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("lxask sec: {error}");
            ExitCode::from(1)
        }
    }
}

fn build_index(path: &Path, catalogue: &Catalogue) -> Result<(), Error> {
    replace_file(path, |tmp| {
        let embed_path = config::embed_model_path();
        if embed_path.exists() {
            let mut embedder = Embedder::load(&embed_path, None)?;
            let mut embed = |texts: &[String]| embedder.embed(texts);
            db::build(tmp, catalogue, Some(&mut embed))
        } else {
            db::build(tmp, catalogue, None)
        }
    })
}

/// Closing a pager early is not an error; other output failures still matter.
fn display(render: impl FnOnce(&mut dyn Write) -> io::Result<()>) -> ExitCode {
    let mut stdout = io::stdout().lock();
    match render(&mut stdout).and_then(|()| stdout.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lxask sec: cannot write output: {error}");
            ExitCode::FAILURE
        }
    }
}

/// `--list-tools` / `--category`: the catalogue with what is installed here.
fn list_tools(args: &SecArgs) -> ExitCode {
    let Some(catalogue) = catalogue() else {
        eprintln!("lxask sec: the security tool knowledge is not installed — lxask sec --install");
        return ExitCode::from(2);
    };
    let environment = detect::detect(catalogue);
    let categories = match args.category.as_deref() {
        Some(category) => {
            if catalogue.categories().iter().any(|c| c == category) {
                vec![category.to_string()]
            } else {
                eprintln!("lxask sec: unknown category {category}; categories: {}", catalogue.categories().join(", "));
                return ExitCode::from(2);
            }
        }
        None => catalogue.categories(),
    };
    display(|out| {
        for category in categories {
            writeln!(out, "{category}:")?;
            for tool in catalogue.category(&category) {
                let installed = environment.is_installed(&tool.binary);
                if args.installed_only && !installed || args.missing_only && installed {
                    continue;
                }
                let mark = if installed { "installed" } else { "not installed" };
                writeln!(out, "  {:<16} [{}] {}", tool.binary, mark, first_sentence(&tool.description))?;
            }
            writeln!(out)?;
        }
        Ok(())
    })
}

fn first_sentence(text: &str) -> &str {
    match text.find(". ") {
        Some(end) => &text[..end + 1],
        None => text,
    }
}

/// `--tool`: everything the catalogue knows about one tool.
fn show_tool(name: &str) -> ExitCode {
    let Some(catalogue) = catalogue() else {
        eprintln!("lxask sec: the security tool knowledge is not installed — lxask sec --install");
        return ExitCode::from(2);
    };
    let tool = catalogue
        .tools
        .iter()
        .find(|tool| tool.binary == name || tool.name.to_lowercase() == name.to_lowercase());
    let Some(tool) = tool else {
        eprintln!("lxask sec: no tool called {name} in the catalogue (lxask sec --list-tools shows what there is)");
        return ExitCode::from(2);
    };
    display(|out| print_tool(out, tool, &detect::detect(catalogue)))
}

fn print_tool(out: &mut dyn Write, tool: &Tool, environment: &Environment) -> io::Result<()> {
    writeln!(out, "{} — {}", tool.name, tool.description)?;
    writeln!(out, "category: {}", tool.category)?;
    let installed = environment.is_installed(&tool.binary);
    if installed {
        writeln!(out, "status: installed")?;
    } else if let Some(hint) = environment.install_hint(tool) {
        writeln!(out, "status: not installed — install with: {hint}")?;
    } else {
        writeln!(out, "status: not installed — no package name known for this distribution")?;
    }
    if !tool.args.is_empty() {
        writeln!(out, "\nkey flags:")?;
        for arg in tool.args.iter().take(20) {
            let flags: Vec<String> = arg.flags.iter().filter(|flag| flag.starts_with('-')).cloned().collect();
            if !flags.is_empty() {
                writeln!(out, "  {:<24} {}", flags.join(", "), arg.text)?;
            }
        }
    }
    if !tool.examples.is_empty() {
        writeln!(out, "\nexamples:")?;
        for example in &tool.examples {
            writeln!(out, "  {}", example.cmd)?;
            writeln!(out, "    — {}", example.title)?;
            if let Some(notes) = &example.notes {
                writeln!(out, "    ({notes})")?;
            }
        }
    }
    if !tool.errors.is_empty() {
        writeln!(out, "\ncommon errors:")?;
        for error in &tool.errors {
            writeln!(out, "  \"{}\"", error.error)?;
            writeln!(out, "    → {}", error.solution)?;
        }
    }
    if !tool.related.is_empty() {
        writeln!(out, "\nrelated tools: {}", tool.related.join(", "))?;
    }
    if !tool.refs.is_empty() {
        writeln!(out, "documentation: {}", tool.refs.join("  "))?;
    }
    Ok(())
}

/// `lxask sec --explain`: check and describe a command from the secask catalogue alone.
fn explain_command(command: &str) -> ExitCode {
    if command.trim().is_empty() {
        return usage_error("--explain takes a command, e.g. lxask sec --explain \"nmap -sS -sV\"");
    }
    let index = match ensure_index() {
        Ok(index) => index,
        Err(error) => {
            eprintln!("lxask sec: {error}");
            return ExitCode::from(1);
        }
    };
    let Some(catalog) = load_catalog(&index) else {
        eprintln!("lxask sec: the index at {} has no catalogue to explain from", index.display());
        return ExitCode::from(1);
    };
    println!("{}", answer::render(&[answer::describe(command, Some(&catalog))], true, None));
    ExitCode::SUCCESS
}

/// Everything a sec question needs but the model: the index's retrieval and validation
/// catalogue, the tool catalogue for notes, and what this machine has. Kept apart from
/// the model so a running server can share one model between lxask and sec questions.
struct SecState {
    retriever: Option<Retriever>,
    catalog: Option<Catalog>,
    environment: Environment,
    catalogue: Catalogue,
}

impl SecState {
    fn load(index: &Path, catalogue: Catalogue) -> Result<SecState, Error> {
        let catalog = load_catalog(index);
        if catalog.is_none() {
            eprintln!("lxask sec: the index has no catalogue; commands are not checked or explained");
        }
        let embed_path = config::embed_model_path();
        let embed: Option<Embed> = if embed_path.exists() {
            let mut embedder = Embedder::load(&embed_path, None)?;
            Some(Box::new(move |texts: &[String]| embedder.embed(texts)))
        } else {
            None
        };
        let retriever = Some(Retriever::new(index, embed, true)?);
        let environment = detect::detect(&catalogue);
        Ok(SecState { retriever, catalog, environment, catalogue })
    }

    fn answer(&mut self, llm: &RefCell<Llm>, question: &str, rag: bool, retry: bool) -> Result<Vec<Step>, Error> {
        llm.borrow_mut().specialize(lxask_core::route::Adapter::Security)?;
        let mut chat = |m: &[Message]| {
            let mut b = llm.borrow_mut();
            b.specialize(lxask_core::route::Adapter::Security).and_then(|_| b.ask(m))
        };
        let mut resample = |m: &[Message], attempt: usize| {
            let mut b = llm.borrow_mut();
            b.specialize(lxask_core::route::Adapter::Security).and_then(|_| b.sample(m, attempt))
        };
        // The second look judges under the precision adapter as in the main path:
        // the security adapter answers, it does not verify, and no release ships
        // one — Security there is the base model guessing.
        let mut verify_chat = |m: &[Message]| {
            let mut b = llm.borrow_mut();
            b.specialize(lxask_core::route::Adapter::Precision).and_then(|_| b.ask(m))
        };
        let environment = &self.environment;
        let retriever = &mut self.retriever;
        let mut search = |task: &str| -> Result<Vec<Doc>, Error> {
            let mut found = match retriever.as_mut() {
                Some(r) if rag => r.search(task, N_COMMANDS, TOP_EXAMPLES, OTHER_EXAMPLES)?,
                _ => Vec::new(),
            };
            annotate(&mut found, environment, &self.catalogue);
            Ok(found)
        };
        answer::answer(
            question,
            &mut chat,
            &mut search,
            self.catalog.as_ref(),
            if retry { Some(&mut resample as &mut answer::Resample) } else { None },
            if config::verify() { Some(&mut verify_chat as &mut answer::Chat) } else { None },
        )
    }
}

/// The CLI's own copy: the model plus the sec state.
struct SecLoaded {
    llm: RefCell<Llm>,
    state: SecState,
}

impl SecLoaded {
    fn load(index: &Path, model: &Path, threads: Option<i32>) -> Result<SecLoaded, Error> {
        let security = config::security_adapter_path();
        let precision = config::precision_adapter_path();
        let model_path = model.to_path_buf();
        let started = std::time::Instant::now();
        let loading = std::thread::spawn(move || lxask_llm::preload(&model_path, None, precision.as_deref(), security.as_deref()));
        let Some(catalogue) = catalogue().cloned() else {
            return Err("the security tool knowledge is not installed — it is an optional download: lxask sec --install".into());
        };
        let state = SecState::load(index, catalogue)?;
        let weights = loading.join().map_err(|_| "loading the model failed")??;
        let llm = Llm::with_model(weights, 2048, threads)?;
        if lxask_core::setting("TIMING").is_some() {
            eprintln!("lxask sec: loaded after {:.2} s", started.elapsed().as_secs_f64());
        }
        Ok(SecLoaded { llm: RefCell::new(llm), state })
    }

    fn answer(&mut self, question: &str, rag: bool, retry: bool) -> Result<Vec<Step>, Error> {
        self.state.answer(&self.llm, question, rag, retry)
    }
}

/// The server's sec side: the state is built on the first sec question and rebuilt
/// whenever the pack file changes, so installing the pack does not need a restart.
/// The pack is parsed here, not through the catalogue() cache — that cache is per
/// process and a server outlives the install that fills it.
pub struct SecServer {
    state: Option<SecState>,
    pack_stamp: Option<std::time::SystemTime>,
}

impl SecServer {
    pub fn new() -> SecServer {
        SecServer { state: None, pack_stamp: None }
    }

    /// The {stdout, stderr, code} reply to a "sec" request, using the model the server
    /// already holds.
    pub fn respond(&mut self, llm: &RefCell<Llm>, message: &serde_json::Value, model: &Path) -> serde_json::Value {
        use serde_json::json;
        let stamp = std::fs::metadata(config::sec_pack_path()).and_then(|meta| meta.modified()).ok();
        if self.state.is_none() || stamp != self.pack_stamp {
            match self.build() {
                Ok((state, built)) => {
                    self.state = Some(state);
                    self.pack_stamp = stamp;
                    if built {
                        eprintln!("lxask: built the security documentation index for a sec question");
                    }
                }
                Err(error) => {
                    self.state = None;
                    self.pack_stamp = None;
                    return json!({"stdout": "", "stderr": format!("lxask sec: {error}"), "code": 1});
                }
            }
        }
        let Some(state) = self.state.as_mut() else {
            return json!({"stdout": "", "stderr": "lxask sec: the security index is unavailable", "code": 1});
        };
        let flag = |key: &str| message.get(key).and_then(serde_json::Value::as_bool).unwrap_or(true);
        let question = message.get("question").and_then(serde_json::Value::as_str).unwrap_or("");
        let steps = match state.answer(llm, question, flag("rag"), flag("retry")) {
            Ok(steps) => steps,
            Err(error) => return json!({"stdout": "", "stderr": format!("lxask sec: {error}"), "code": 1}),
        };
        let command_only = message.get("command_only").and_then(serde_json::Value::as_bool).unwrap_or(false);
        let (stdout, stderr) = render_answer(&steps, question, state, command_only, flag("explain"));
        // A question from another machine is remembered there from the steps it gets
        // back; a local one is remembered here (feedback.rs).
        if message.get("network").and_then(serde_json::Value::as_bool) != Some(true) {
            feedback::remember(question, &steps, model, None);
        }
        let asked: Vec<serde_json::Value> = steps.iter().map(|s| json!({"task": s.task, "command": s.command})).collect();
        json!({"stdout": stdout, "stderr": stderr, "code": 0, "steps": asked, "model": feedback::file_name(model)})
    }

    /// Parse the pack fresh and make sure its index exists, then load the state;
    /// true when the index had to be built for this question.
    fn build(&self) -> Result<(SecState, bool), Error> {
        let pack = config::sec_pack_path();
        if !pack.exists() {
            return Err("the security tool knowledge is not installed — it is an optional download: lxask sec --install".into());
        }
        let catalogue = Catalogue::load_pack_file(&pack)
            .map_err(|error| Error::from(format!("the security catalogue at {} is broken ({error}) — reinstall it: lxask sec --install", pack.display())))?;
        let index = config::sec_index_path();
        let built = db::needs_build(&index, catalogue.hash());
        if built {
            build_index(&index, &catalogue)?;
        }
        Ok((SecState::load(&index, catalogue)?, built))
    }
}

/// Tell the model what tools the retrieved documentation needs before it chooses one.
/// Availability belongs next to the documentation, not only after the command is made.
fn annotate(docs: &mut Vec<Doc>, environment: &Environment, catalogue: &Catalogue) {
    let installed = environment.installed_tools();
    let mut summary = format!("This machine: {} {}, {}. Security tools installed: ", environment.distro, environment.arch, environment.family);
    summary.push_str(&if installed.is_empty() { "none of the catalogue".to_string() } else { installed.join(", ") });
    docs.insert(0, Doc { cmd: "environment".to_string(), title: "this machine".to_string(), body: summary, source: "tldr".to_string(), score: 0.0 });

    let mut relevant: Vec<&Tool> = Vec::new();
    for doc in docs.iter_mut().skip(1) {
        let Some(tool) = catalogue.by_binary(&doc.cmd) else { continue };
        if !relevant.iter().any(|candidate| candidate.binary == tool.binary) {
            relevant.push(tool);
        }
        doc.body.push_str(&format!("\nTool availability: {}", tool_status(tool, environment)));
    }
    if !relevant.is_empty() {
        let details: Vec<String> = relevant.iter().take(3).map(|tool| tool_status(tool, environment)).collect();
        docs.insert(1, Doc {
            cmd: "tool preflight".to_string(),
            title: "choose an available tool first".to_string(),
            body: format!(
                "Prefer an installed tool that fully meets the task. A missing tool is a prerequisite, not an installed equivalent. Relevant retrieved tools: {}",
                details.join("; ")
            ),
            source: "tldr".to_string(),
            score: 0.0,
        });
    }
}

/// A concise, factual availability line used in both retrieval context and output.
fn tool_status(tool: &Tool, environment: &Environment) -> String {
    if environment.is_installed(&tool.binary) {
        format!("{}: installed", tool.binary)
    } else if let Some(hint) = environment.install_hint(tool) {
        format!("{}: not installed — install with: {hint}", tool.binary)
    } else {
        format!("{}: not installed — no package name known for this distribution", tool.binary)
    }
}

/// Which catalogue tools a generated command line uses, through the same shell parser
/// used for validation. That handles sudo, pipes, shell snippets and wrappers correctly.
fn tools_in<'a>(command: &str, catalogue: &'a Catalogue, catalog: Option<&Catalog>) -> Vec<&'a Tool> {
    let programs: Vec<String> = catalog
        .and_then(|catalog| uses(command, catalog).ok())
        .map(|found| found.into_iter().map(|used| used.program).collect())
        .unwrap_or_else(|| command.split_whitespace().map(str::to_string).collect());
    programs.iter().filter_map(|program| catalogue.by_binary(program)).fold(Vec::new(), |mut found, tool| {
        if !found.iter().any(|candidate: &&Tool| candidate.binary == tool.binary) {
            found.push(tool);
        }
        found
    })
}

fn intrusive(tool: &Tool) -> bool {
    lxask_sec::catalogue::Catalogue::intrusive_categories().contains(&tool.category.as_str())
}

/// The requirements and authorization notes an answer carries for the selected tools.
fn answer_notes(steps: &[Step], state: &SecState) -> (Vec<String>, Vec<String>) {
    let mut requirements = Vec::new();
    let mut notes = Vec::new();
    for step in steps {
        for tool in tools_in(&step.command, &state.catalogue, state.catalog.as_ref()) {
            let mut requirement = tool_status(tool, &state.environment);
            if !tool.dependencies.is_empty() {
                requirement.push_str(&format!("; dependencies: {}", tool.dependencies.join(", ")));
            }
            requirements.push(requirement);
            if intrusive(tool) {
                notes.push("only run this against systems you own or are authorized to test".to_string());
            }
        }
        if state.catalog.as_ref().and_then(|catalog| uses(&step.command, catalog).ok()).is_some_and(|found| found.iter().any(|used| used.program == "sudo")) {
            requirements.push("privilege: this command uses sudo".to_string());
        }
    }
    requirements.dedup();
    notes.dedup();
    (requirements, notes)
}

/// (stdout, stderr) as the CLI would print them: with command_only the command line is
/// stdout and every note goes to stderr; otherwise the rendered answer carries them.
fn render_answer(steps: &[Step], question: &str, state: &SecState, command_only: bool, explain: bool) -> (String, String) {
    let (requirements, notes) = answer_notes(steps, state);
    if command_only {
        let (line, command_notes) = answer::render_command_line(steps, question);
        let mut stderr = command_notes;
        for requirement in &requirements {
            if !stderr.is_empty() {
                stderr.push('\n');
            }
            stderr.push_str(&format!("requirement: {requirement}"));
        }
        for note in &notes {
            if !stderr.is_empty() {
                stderr.push('\n');
            }
            stderr.push_str(&format!("note: {note}"));
        }
        (line, stderr)
    } else {
        let mut out = answer::render(steps, explain, Some(question));
        if !requirements.is_empty() {
            out.push_str("\nrequirements:");
            for requirement in &requirements {
                out.push_str(&format!("\n  {requirement}"));
            }
        }
        for note in &notes {
            out.push_str(&format!("\nnote: {note}"));
        }
        (out, String::new())
    }
}

/// Why no server answered, or the reply printed and done.
enum ServerAsk {
    Answered(ExitCode),
    Missing,
    Stale,
    Broken(String),
}

/// The running server's answer to the sec question, printed as a local one would be.
/// A server answer is an answer even when it is an error reply — the same error would
/// come out of the local path, so there is nothing to fall back for.
fn ask_server(question: &str, args: &SecArgs) -> ServerAsk {
    use serde_json::{json, Value};
    let message = json!({
        "type": "sec", "question": question, "rag": !args.no_rag, "retry": !args.no_retry,
        "explain": !args.no_explain, "command_only": args.command_only,
    });
    let reply = match server::request(message, None, server::ANSWER_TIMEOUT) {
        Ok(reply) => reply,
        Err(server::Failure::NoServer) => return ServerAsk::Missing,
        Err(server::Failure::Broken(reason)) => return ServerAsk::Broken(reason),
    };
    if let Some(stale) = reply.get("stale") {
        eprintln!(
            "lxask sec: the running server is lxask {}, this is {}; answering here (restart it: lxask --stop; lxask --serve)",
            stale.as_str().unwrap_or("?"),
            server::VERSION
        );
        return ServerAsk::Stale;
    }
    let text = |key: &str| reply.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    if !text("stderr").is_empty() {
        eprintln!("{}", text("stderr"));
    }
    if !text("stdout").is_empty() {
        println!("{}", text("stdout"));
    }
    ServerAsk::Answered(ExitCode::from(reply.get("code").and_then(Value::as_u64).unwrap_or(0) as u8))
}

/// The sec answer path: a running server answers from the model it already holds;
/// without one, load everything here. `--threads` asks for a local answer, like lxask.
fn ask(args: &SecArgs) -> ExitCode {
    let question = args.question.join(" ");
    if question.trim().is_empty() {
        return usage_error("say what you want to do, e.g. lxask sec \"scan my network for open ports\"");
    }
    if let Some(asked) = lxask_core::clarify::clarification(&question) {
        println!("{asked}");
        return ExitCode::from(3);
    }
    if args.threads.is_none() {
        let mut found = ask_server(&question, args);
        if matches!(found, ServerAsk::Missing) && config::serve_auto() {
            eprintln!("lxask sec: starting up; loading the model makes the first answer slower");
            if server::start_and_wait(server::START_TIMEOUT) {
                found = ask_server(&question, args);
            }
        }
        match found {
            ServerAsk::Answered(code) => return code,
            ServerAsk::Stale | ServerAsk::Missing => {}
            ServerAsk::Broken(reason) => eprintln!("lxask sec: the running server did not answer ({reason}); answering here"),
        }
    }
    let index = match ensure_index() {
        Ok(index) => index,
        Err(error) => {
            eprintln!("lxask sec: {error}");
            return ExitCode::from(1);
        }
    };
    let model = args_model();
    if !model.exists() {
        eprintln!("lxask sec: no model at {} (run install.sh, or set LXASK_MODEL)", model.display());
        return ExitCode::from(2);
    }
    let mut loaded = match SecLoaded::load(&index, &model, args.threads) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprintln!("lxask sec: {error}");
            return ExitCode::from(1);
        }
    };
    let steps = match loaded.answer(&question, !args.no_rag, !args.no_retry) {
        Ok(steps) => steps,
        Err(error) => {
            eprintln!("lxask sec: {error}");
            return ExitCode::from(1);
        }
    };
    feedback::remember(&question, &steps, &model, None);

    let (stdout, stderr) = render_answer(&steps, &question, &loaded.state, args.command_only, !args.no_explain);
    if !stderr.is_empty() {
        eprintln!("{stderr}");
    }
    println!("{stdout}");
    ExitCode::SUCCESS
}

fn args_model() -> PathBuf {
    config::model_path()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lxask_core::validate::build_catalog;
    use std::collections::HashMap;

    fn test_catalogue() -> &'static Catalogue {
        static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
        CATALOGUE.get_or_init(|| {
            Catalogue::load_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../secask/tools").as_path())
                .expect("repository secask tool files are valid")
        })
    }

    fn args(argv: &[&str]) -> SecArgs {
        let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        match parse(&argv) {
            Parsed::Run(args) => args,
            Parsed::Exit(_) => panic!("parse failed for {argv:?}"),
        }
    }

    #[test]
    fn parses_a_question() {
        let parsed = args(&["scan", "this", "network"]);
        assert_eq!(parsed.question.join(" "), "scan this network");
    }

    #[test]
    fn explain_collects_the_rest_of_the_line() {
        let parsed = args(&["--explain", "nmap", "-sS", "-sV"]);
        assert_eq!(parsed.explain.join(" "), "nmap -sS -sV");
    }

    #[test]
    fn parses_listing_options() {
        let parsed = args(&["--list-tools", "--installed"]);
        assert!(parsed.list_tools && parsed.installed_only);
        let parsed = args(&["--category", "forensics", "--missing"]);
        assert_eq!(parsed.category.as_deref(), Some("forensics"));
        assert!(parsed.missing_only);
    }

    #[test]
    fn tools_in_uses_the_command_parser_for_wrappers_and_pipes() {
        let catalogue = test_catalogue();
        let catalog = build_catalog(["sudo", "nmap", "subfinder", "httpx", "sh"], [], [], []);
        let tools = tools_in("sudo -E nmap -sV 10.0.0.5", catalogue, Some(&catalog));
        assert!(tools.iter().any(|t| t.binary == "nmap"));
        let tools = tools_in("subfinder -d x -silent | httpx -silent", catalogue, Some(&catalog));
        assert!(tools.iter().any(|t| t.binary == "httpx"));
        assert!(tools_in("sh -c 'nmap -sV 10.0.0.5'", catalogue, Some(&catalog)).iter().any(|t| t.binary == "nmap"));
        assert!(tools_in("cat file.txt", catalogue, Some(&catalog)).iter().all(|t| t.binary != "nmap"));
    }

    #[test]
    fn selected_tool_requirements_report_availability_dependencies_and_sudo() {
        let catalogue = test_catalogue().clone();
        let catalog = build_catalog(["sudo", "nmap"], [], [], []);
        let environment = Environment {
            distro: "ubuntu".to_string(), family: "debian".to_string(), arch: "x86_64",
            installed: HashMap::from([(String::from("nmap"), false)]),
        };
        let state = SecState { retriever: None, catalog: Some(catalog), environment, catalogue };
        let (requirements, notes) = answer_notes(&[Step { command: "sudo nmap -sV 127.0.0.1".to_string(), ..Step::default() }], &state);
        assert!(requirements.iter().any(|line| line.contains("nmap: not installed") && line.contains("sudo apt install nmap")));
        assert!(requirements.iter().any(|line| line == "privilege: this command uses sudo"));
        assert!(!notes.is_empty());
    }

    #[test]
    fn retrieved_tool_docs_carry_preflight_availability() {
        let catalogue = test_catalogue();
        let environment = Environment {
            distro: "ubuntu".to_string(), family: "debian".to_string(), arch: "x86_64",
            installed: HashMap::from([(String::from("nmap"), false)]),
        };
        let mut docs = vec![Doc {
            cmd: "nmap".to_string(), title: "scan a host".to_string(), body: "nmap -sV HOST".to_string(),
            source: "tldr".to_string(), score: 0.0,
        }];
        annotate(&mut docs, &environment, catalogue);
        assert!(docs.iter().any(|doc| doc.cmd == "tool preflight" && doc.body.contains("nmap: not installed")));
        assert!(docs.iter().any(|doc| doc.cmd == "nmap" && doc.body.contains("Tool availability: nmap: not installed")));
    }

    #[test]
    fn first_sentence_cuts_at_the_first_full_stop() {
        assert_eq!(first_sentence("One two. Three four."), "One two.");
        assert_eq!(first_sentence("No stop"), "No stop");
    }
}
