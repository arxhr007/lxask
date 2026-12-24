//! From a question to checked, explained steps. The model, the search and the
//! catalogue are passed in; the checks may consult local programs and parse shell.
//!
//! ```text
//! question -> split into tasks -> per task: retrieve -> command -> validate and check
//!          against the task (another try if either objects) -> explain -> safety
//! ```

use crate::constraints;
use crate::explain::{self, explain, Described};
use crate::prompt::{build_messages, parse_answer, Doc, Message};
use crate::py::{self, LazyRe};
use crate::re;
use crate::safety::find_warnings;
use crate::split::tasks_for;
use crate::validate::{check, Catalog};
use crate::verify;
use crate::Error;

static WORD_TOTAL: LazyRe = re!(r"\b(?:how many words|(?:count|number|total)\b[^.!?]*\bwords\b|word count)\b", "i");
static FINAL_LINES: LazyRe = re!(r"(?:^\s*|\b(?:print|show|display|read|get|output)\s+(?:me\s+)?(?:the\s+)?)(?:last|final)\s+(?:\w+\s+)?lines?\b", "i");
static RECURSIVE: LazyRe = re!(r"\b(?:recursiv\w*|subdirector(?:y|ies)|nested directories)\b", "i");
static LIST_FILES: LazyRe = re!(r"\b(?:list|show|print)\b.*\bfiles\b", "i");
static REMOVE_ONE: LazyRe = re!(r#"^\s*(?:delete|remove)\s+(?:the\s+(?:single\s+)?file\s+(?:named\s+)?)?(?:'[^']+'|"[^"]+"|[\w./-]+\.[\w-]+)\s*(?:[.,!?]|without\b|$)"#, "i");

// A worked example uses other operands, so the actual task still supplies its own
// files and counts. Only demonstrate alternatives the request allows.
fn alternative_example(task: &str, excluded: &[String]) -> Option<(&'static str, &'static str)> {
    let has = |program: &str| excluded.iter().any(|p| p == program);
    if has("wc") && !has("awk") && WORD_TOTAL.is_match(task) {
        Some(("Count all words in 'meeting notes.md' without wc", "awk '{total+=NF} END {print total+0}' 'meeting notes.md'"))
    } else if has("tail") && !has("awk") && FINAL_LINES.is_match(task) {
        Some(("Show the last 8 lines of messages.log without tail",
            "awk -v n=8 'n>0 {a[NR%n]=$0} END {for(i=(NR>n?NR-n+1:1);i<=NR;i++) print a[i%n]}' messages.log"))
    } else if has("find") && !has("bash") && !has("printf") && !has("shopt")
        && RECURSIVE.is_match(task) && LIST_FILES.is_match(task)
        && constraints::requirements(task).iter().any(|(kind, _, _)| *kind == "extension")
    {
        Some(("List regular .md files recursively under manuals without find",
            r#"(shopt -s globstar nullglob dotglob; for f in manuals/**/*.md; do if [[ -f "$f" && ! -L "$f" ]]; then printf '%s\n' "$f"; fi; done)"#))
    } else if has("rm") && !has("unlink") && REMOVE_ONE.is_match(task) {
        Some(("Remove the file 'obsolete note.md' without rm", "unlink -- 'obsolete note.md'"))
    } else {
        None
    }
}

pub const RETRIES: usize = 2;

/// The model, as the flow sees it: messages in, reply text out (None if nothing usable).
pub type Chat<'a> = dyn FnMut(&[Message]) -> Result<Option<String>, Error> + 'a;
/// Another answer to the same messages; the number is the attempt, so each try differs.
pub type Resample<'a> = dyn FnMut(&[Message], usize) -> Result<Option<String>, Error> + 'a;
pub type Search<'a> = dyn FnMut(&str) -> Result<Vec<Doc>, Error> + 'a;

/// How sure the model was of a reply. Both only fall as the reply goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sure {
    /// the probability of its least probable token
    pub least: f32,
    /// the log-probability of the whole of it
    pub whole: f32,
}

impl Sure {
    pub const CERTAIN: Sure = Sure { least: 1.0, whole: 0.0 };
    pub const NOT_AT_ALL: Sure = Sure { least: 0.0, whole: f32::NEG_INFINITY };

    pub fn below(self, limit: Sure) -> bool {
        self.least < limit.least || self.whole < limit.whole
    }
}

/// How sure the model behind a `Chat` and a `Resample` is of what it writes.
pub trait Confidence {
    /// of its last reply
    fn sure(&mut self) -> Sure;
    /// Until told otherwise, replies are given up (None) as soon as it is less sure than this.
    fn give_up_below(&mut self, limit: Sure);
}

/// The least probable token an answer written without the notes may have and still stand:
/// lower where it runs a program the search came up with too. The model knows the common
/// tools without the notes, but not the rare ones.
pub const DRAFT_AGREED: f32 = 0.4;
pub const DRAFT_ALONE: f32 = 0.8;
/// The least an answer may be sure of as a whole. With none that is, up to MORE_ANSWERS are
/// sampled; the surest is kept, and shown as unverified if it is still below: in a sandbox
/// two in three of those were wrong. All chosen on the training tasks (docs/accuracy.md).
pub const DOUBTFUL: f32 = -2.5;
pub const MORE_ANSWERS: usize = 3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub task: String,
    /// empty when the model produced nothing usable
    pub command: String,
    /// what the validator could not confirm
    pub issues: Vec<String>,
    /// what the task asks for and the command lacks
    pub misses: Vec<String>,
    /// a documented example to fall back on, shown when there are issues
    pub closest: String,
    pub described: Vec<Described>,
    /// destructive-command warnings
    pub warnings: Vec<String>,
    /// what retrieval gave the model
    pub notes: Vec<Doc>,
    /// answers asked for before this one was kept
    pub tries: usize,
    /// whether it was written without the notes, and kept
    pub drafted: bool,
    /// how sure the model was of it, where that was asked
    pub sure: Option<Sure>,
}

impl Step {
    pub fn new(task: &str) -> Step {
        Step { task: task.to_string(), tries: 1, ..Step::default() }
    }
}

#[derive(Default)]
struct Checked {
    command: String,
    issues: Vec<String>,
    misses: Vec<String>,
    uses_excluded: bool,
}

impl Checked {
    /// A command nothing objects to.
    fn flawless(&self) -> bool {
        !self.command.is_empty() && self.issues.is_empty() && self.misses.is_empty()
    }

    fn rank(&self) -> (bool, bool, usize) {
        (self.command.is_empty(), self.uses_excluded, self.issues.len() + self.misses.len())
    }
}

fn checked(task: &str, reply: Option<String>, catalog: Option<&Catalog>, request: &str) -> Checked {
    let command = constraints::repair(&parse_answer(&reply.unwrap_or_default()), task);
    // the split may have dropped "no sudo" from the task; the request still says it
    let command = constraints::ruled_out_repair(&command, request);
    if command.is_empty() {
        return Checked::default();
    }
    let issues = match catalog {
        Some(catalog) => check(&command, catalog, true).into_iter().map(|i| i.detail).collect(),
        None => Vec::new(),
    };
    let misses = constraints::check(task, &command, request);
    let uses_excluded = misses.iter().any(|m| m.kind == "forbidden");
    Checked { command, issues, misses: misses.into_iter().map(|m| m.detail).collect(), uses_excluded }
}

/// One answer to a task as the flow would check it, for measuring (`lxask batch` with
/// "samples") and for labelling training data.
pub struct Candidate {
    pub command: String,
    pub issues: Vec<String>,
    pub misses: Vec<String>,
}

/// The model's `reply` to `question` as one task, repaired and checked like an answer.
pub fn candidate(question: &str, reply: Option<String>, catalog: Option<&Catalog>) -> Candidate {
    let Checked { command, issues, misses, .. } = checked(question, reply, catalog, question);
    Candidate { command, issues, misses }
}

/// The notes a task is answered from: what the search found, less the programs it rules
/// out ("without lsof": notes on lsof would only talk the model into it).
fn usable(mut notes: Vec<Doc>, task: &str, ruled: &[String], catalog: Option<&Catalog>) -> Vec<Doc> {
    notes.retain(|doc| !ruled.contains(&crate::retrieve::program(&doc.cmd).to_lowercase()));
    // tldr documents git-extras (`git create-branch`) beside git, and a note on it
    // has the model answer with a command most systems do not have
    if let Some(catalog) = catalog {
        notes.retain(|doc| !catalog.is_add_on(&doc.cmd) || names_page(task, &doc.cmd));
    }
    notes
}

/// The prompt for `question` as one task, with the notes and the worked example the flow
/// would give it.
pub fn prompt_for(question: &str, notes: Vec<Doc>, catalog: Option<&Catalog>) -> Vec<Message> {
    let ruled = constraints::forbidden(question);
    prompt(question, question, &usable(notes, question, &ruled, catalog), &ruled)
}

fn prompt(task: &str, instruction: &str, notes: &[Doc], ruled: &[String]) -> Vec<Message> {
    let mut messages = build_messages(instruction, notes);
    if let Some((example, command)) = alternative_example(task, ruled) {
        messages.splice(1..1, [
            Message { role: "user", content: format!("Question: {example}") },
            Message { role: "assistant", content: crate::prompt::format_answer(command) },
        ]);
    }
    messages
}

// The literals a split must keep: they decide which files a step touches. Tasks are
// written in words, and the training data's tasks often name a path or a count in words
// too ("the nginx access log", "first six lines"), so for other kinds a task list that
// lacks a literal is not evidence of a bad split (a third of good ones do).
const SPLIT_KEEPS: &[&str] = &["extension", "size", "duration"];

/// Whether `command` runs a program the search came up with, going by its first one.
fn found_too(command: &str, notes: &[Doc], catalog: &Catalog) -> bool {
    let programs = crate::validate::uses(command, catalog).unwrap_or_default();
    let first = programs.iter().map(|used| used.program.as_str()).find(|name| !crate::validate::WRAPPERS.contains(name));
    first.is_some_and(|first| notes.iter().any(|doc| crate::retrieve::program(&doc.cmd) == first))
}

/// The answer of `pick`, with how many it was chosen from.
struct Picked {
    answer: Checked,
    sure: Sure,
    tries: usize,
    drafted: bool,
}

/// The answer to one task when the model says how sure it is. Reading the notes is most of
/// the time an answer takes, so one is written without them first (`bare`), and kept if the
/// model is sure of it. Otherwise the notes are read (`noted`), and while the model doubts
/// what it wrote a few more answers are sampled: they share the prompt, so each costs only
/// its own few tokens. Of the answers the checks find nothing wrong with, the surest is
/// kept; with none, the answer from the notes, for the caller to try again. What can no
/// longer be kept is not written to its end.
#[allow(clippy::too_many_arguments)]
fn pick(
    task: &str,
    question: &str,
    bare: &[Message],
    noted: &[Message],
    notes: &[Doc],
    catalog: &Catalog,
    chat: &mut Chat,
    resample: Option<&mut Resample>,
    model: &mut dyn Confidence,
) -> Result<Picked, Error> {
    let mut draft = None;
    if !notes.is_empty() {
        model.give_up_below(Sure { least: DRAFT_AGREED, ..Sure::NOT_AT_ALL });
        let answer = checked(task, chat(bare)?, Some(catalog), question);
        let sure = model.sure();
        model.give_up_below(Sure::NOT_AT_ALL);
        if answer.flawless() {
            if sure.least >= if found_too(&answer.command, notes, catalog) { DRAFT_AGREED } else { DRAFT_ALONE } {
                return Ok(Picked { answer, sure, tries: 1, drafted: true });
            }
            draft = Some((sure, answer));
        }
    }
    let mut answer = checked(task, chat(noted)?, Some(catalog), question);
    let mut sure = model.sure();
    let mut tries = 1;
    if let Some((drafted, written)) = draft {
        if !answer.flawless() || drafted.whole > sure.whole {
            (sure, answer) = (drafted, written);
        }
    }
    if let (Some(resample), true) = (resample, answer.flawless()) {
        while sure.whole < DOUBTFUL && tries <= MORE_ANSWERS {
            model.give_up_below(Sure { whole: sure.whole, ..Sure::NOT_AT_ALL });
            let other = checked(task, resample(noted, tries - 1)?, Some(catalog), question);
            tries += 1;
            if other.flawless() && model.sure().whole > sure.whole {
                (sure, answer) = (model.sure(), other);
            }
        }
        model.give_up_below(Sure::NOT_AT_ALL);
    }
    Ok(Picked { answer, sure, tries, drafted: false })
}

/// The request's literals that `text` (tasks, or commands) does not keep.
fn lost(question: &str, text: &str, kinds: Option<&[&str]>) -> Vec<String> {
    constraints::check(question, text, "")
        .into_iter()
        // slips and ruled-out programs are judged per command, not over the whole answer
        .filter(|miss| !matches!(miss.kind, "slip" | "forbidden") && kinds.map_or(true, |k| k.contains(&miss.kind)))
        .map(|miss| miss.detail)
        .collect()
}

/// The tasks of a request. A split that loses which files the request is about ("delete
/// .log files" -> "delete files") makes every step answer the wrong task, so with
/// `resample` it is tried again, and the split that keeps the most is used.
pub fn split(question: &str, chat: &mut Chat, mut resample: Option<&mut Resample>) -> Result<Vec<String>, Error> {
    let mut failure: Option<Error> = None;
    let mut tasks = tasks_for(question, &mut |m: &[Message]| guard(chat(m), &mut failure));
    if let Some(error) = failure.take() {
        return Err(error);
    }
    let Some(resample) = resample.as_deref_mut() else { return Ok(tasks) };
    if tasks.len() < 2 {
        return Ok(tasks);
    }
    let mut missing = lost(question, &tasks.join(" ; "), Some(SPLIT_KEEPS));
    for attempt in 0..RETRIES {
        if missing.is_empty() {
            break;
        }
        let candidate = tasks_for(question, &mut |m: &[Message]| guard(resample(m, attempt), &mut failure));
        if let Some(error) = failure.take() {
            return Err(error);
        }
        let candidate_missing = lost(question, &candidate.join(" ; "), Some(SPLIT_KEEPS));
        if candidate.len() >= 2 && candidate_missing.len() < missing.len() {
            tasks = candidate;
            missing = candidate_missing;
        }
    }
    Ok(tasks)
}

/// `tasks_for` takes an infallible model; a failed call is kept here and raised after.
fn guard(reply: Result<Option<String>, Error>, failure: &mut Option<Error>) -> Option<String> {
    match reply {
        Ok(reply) => reply,
        Err(error) => {
            failure.get_or_insert(error);
            None
        }
    }
}

/// What the request asks for that no step's command has, for a multi-step answer (a
/// single step is checked against the request itself).
pub fn unhandled(question: &str, steps: &[Step]) -> Vec<String> {
    let commands: Vec<&str> = steps.iter().map(|s| s.command.as_str()).filter(|c| !c.is_empty()).collect();
    if steps.len() < 2 || commands.is_empty() {
        return Vec::new();
    }
    lost(question, &commands.join(" ; "), None)
        .into_iter()
        .map(|text| text.replace("the command does not", "none of the commands"))
        .collect()
}

/// The attempt number `answer` gives its last try at a request that rules a program out:
/// an answer from a model that cannot write that program's name. Whoever cannot do that
/// answers None.
pub const STEERED: usize = usize::MAX;

/// Whether an answer written with a program barred may be shown. It is what the model
/// would not have written by itself, and in a sandbox half of such answers were wrong, so
/// one that can do harm stays withheld.
fn presentable(steered: &Checked, catalog: Option<&Catalog>) -> bool {
    !steered.command.is_empty()
        && catalog.is_some()
        && steered.issues.is_empty()
        && steered.misses.is_empty()
        && find_warnings(&steered.command).is_empty()
        && !crate::validate::programs_run(&steered.command).iter().any(|name| matches!(name.as_str(), "sudo" | "su" | "doas" | "sudoedit"))
}

/// One step per task in the question. Without a catalogue, commands are not validated or
/// explained. With `resample`, an answer that is missing, or that the validator or the
/// task check objects to, gets up to RETRIES more tries, and the one with the fewest
/// objections is kept (the first answer on a tie). When all of them run an excluded
/// program, one more is asked for with that program barred (STEERED), shown unverified if
/// it is harmless and withheld otherwise. With `verify`, an answer nothing
/// objected to gets a second look from the model (lxask_core::verify): a "wrong" is one
/// more objection, retried like the others, and one still doubted is marked unverified.
pub fn answer(
    question: &str,
    chat: &mut Chat,
    search: &mut Search,
    catalog: Option<&Catalog>,
    resample: Option<&mut Resample>,
    verify: Option<&mut Chat>,
) -> Result<Vec<Step>, Error> {
    answer_sure(question, chat, search, catalog, resample, verify, None)
}

/// `answer`, but with `confidence` each task is first answered without the notes, which are
/// read only when the model is not sure of that. How sure it is also settles which of several
/// answers is kept, and which is shown as unverified (`pick`). Needs the catalogue: an answer has to
/// pass its checks first.
pub fn answer_sure(
    question: &str,
    chat: &mut Chat,
    search: &mut Search,
    catalog: Option<&Catalog>,
    mut resample: Option<&mut Resample>,
    mut verify: Option<&mut Chat>,
    mut confidence: Option<&mut dyn Confidence>,
) -> Result<Vec<Step>, Error> {
    if let Some(command) = crate::known::command(question) {
        return Ok(vec![finished(Step { task: question.to_string(), command, tries: 1, ..Step::default() }, catalog)]);
    }
    let mut steps = Vec::new();
    let ruled_out = constraints::forbidden(question);
    let mut tasks = split(question, chat, resample.as_deref_mut())?;
    // A one-step paraphrase can lose both the restriction and what the replacement
    // is supposed to accomplish. The original question already fits one prompt.
    if tasks.len() == 1 && !ruled_out.is_empty() {
        tasks[0] = question.to_owned();
    }
    for task in tasks {
        let mut ruled = constraints::forbidden(&task);
        let inherited: Vec<_> = ruled_out.iter().filter(|p| !ruled.contains(p)).cloned().collect();
        let instruction = if inherited.is_empty() { task.clone() } else { format!("{task} without {}", inherited.join(" or ")) };
        ruled.extend(inherited);
        let notes = usable(search(&task)?, &task, &ruled, catalog);
        let messages = prompt(&task, &instruction, &notes, &ruled);
        let (mut best, mut sure, mut tries, drafted) = match (confidence.as_deref_mut(), catalog) {
            (Some(model), Some(catalog)) => {
                let bare = prompt(&task, &instruction, &[], &ruled);
                let picked = pick(&task, question, &bare, &messages, &notes, catalog, chat, resample.as_deref_mut(), model)?;
                (picked.answer, Some(picked.sure), picked.tries, picked.drafted)
            }
            _ => (checked(&task, chat(&messages)?, catalog, question), None, 1, false),
        };
        if let Some(resample) = resample.as_deref_mut() {
            while !best.flawless() && tries <= RETRIES {
                let feedback;
                let retry_prompt = if !ruled.is_empty() && !best.command.is_empty() {
                    let reasons: Vec<_> = best.misses.iter().chain(&best.issues).map(String::as_str).collect();
                    feedback = verify::retry_messages(&messages, &best.command, &reasons.join("; "));
                    &feedback
                } else {
                    &messages
                };
                let candidate = checked(&task, resample(retry_prompt, tries - 1)?, catalog, question);
                tries += 1;
                if candidate.rank() < best.rank() {
                    best = candidate;
                    sure = confidence.as_deref_mut().map(|model| model.sure());
                }
            }
        }
        if best.uses_excluded {
            if let Some(resample) = resample.as_deref_mut() {
                let steered = checked(&task, resample(&messages, STEERED)?, catalog, question);
                tries += 1;
                if presentable(&steered, catalog) {
                    best = steered;
                    sure = None; // it was kept from writing what it was surest of
                    best.misses.push(format!("lxask was kept from using {} here: check that this does what you asked", ruled.join(" or ")));
                }
            }
        }
        if best.uses_excluded {
            let mut step = Step::new(&task);
            step.tries = tries;
            step.misses = best.misses;
            step.notes = notes;
            steps.push(step);
            continue;
        }
        let Checked { mut command, mut issues, mut misses, .. } = best;
        // The second look needs the catalogue: its evidence is what the options used are
        // documented to do plus the retrieved notes, and with neither it only guesses.
        let mut doubted = false;
        let mut doubt = String::new();
        let mut doubted_first = None;
        if let (Some(look), Some(catalog)) = (verify.as_deref_mut(), catalog) {
            let mut retried = 0;
            while !command.is_empty() && issues.is_empty() && misses.is_empty() {
                if retried == 0 && !verify::worth_a_look(&command, catalog, &ruled) {
                    break;
                }
                // A retry was requested to resolve an actual doubt. It must get its
                // own look even when it happens to be simpler than the first answer.
                let described = explain(&command, catalog);
                let reply = look(&verify::messages(&task, &command, &notes, &described, &ruled))?.unwrap_or_default();
                let Some(reason) = verify::objection(&reply, &command, &task) else { break };
                doubted = true;
                doubt = reason;
                if retried == verify::RETRIES {
                    break;
                }
                let Some(resample) = resample.as_deref_mut() else { break };
                retried += 1;
                if doubted_first.is_none() {
                    doubted_first = Some((command.clone(), doubt.clone()));
                }
                let candidate = checked(&task, resample(&verify::retry_messages(&messages, &command, &doubt), tries - 1)?, Some(catalog), question);
                tries += 1;
                // The retry keeps the doubt unless it changes the command and answers
                // cleanly. Repeating it has the same evidence and needs no new judgment.
                if candidate.command.is_empty() || candidate.command == command || !candidate.issues.is_empty() || !candidate.misses.is_empty() {
                    break;
                }
                (command, issues, misses) = (candidate.command, candidate.issues, candidate.misses);
                sure = None; // written to an objection, not to the request alone
                doubted = false;
                doubt.clear();
            }
        }
        // both doubted: the first answer — the model's best — is the one shown,
        // with its own doubt
        if doubted {
            if let Some((first_command, first_doubt)) = doubted_first {
                command = first_command;
                doubt = first_doubt;
            }
            misses.push(if doubt.is_empty() {
                "the second look judges this answer wrong".to_string()
            } else {
                format!("the second look judges this answer wrong: {doubt}")
            });
        }
        if !command.is_empty() && issues.is_empty() && misses.is_empty() && sure.is_some_and(|sure| sure.whole < DOUBTFUL) {
            misses.push("the model was unsure of this answer".to_string());
        }
        steps.push(finished(Step { task, command, issues, misses, notes, tries, drafted, sure, ..Step::default() }, catalog));
    }
    Ok(steps)
}

/// Whether the task itself names what `page` documents ("create-branch", "extras").
fn names_page(task: &str, page: &str) -> bool {
    let task = task.to_lowercase();
    task.contains("extras") || page.split_once(' ').is_some_and(|(_, name)| task.contains(&name.to_lowercase()))
}

/// The step with its warnings and what its command's parts are documented to do.
fn finished(mut step: Step, catalog: Option<&Catalog>) -> Step {
    if step.command.is_empty() {
        return step;
    }
    step.warnings = find_warnings(&step.command);
    if let Some(catalog) = catalog {
        step.described = explain(&step.command, catalog);
        if !step.issues.is_empty() {
            step.closest = step
                .notes
                .iter()
                .find(|doc| doc.source == "tldr" && !doc.body.is_empty())
                .map(|doc| doc.body.clone())
                .unwrap_or_default();
        }
    }
    step
}

/// A command someone already has, checked and described the way an answer is
/// (`lxask --explain`): no model, only the catalogue, shell syntax and the safety rules.
pub fn describe(command: &str, catalog: Option<&Catalog>) -> Step {
    let command = py::strip(command).to_string();
    let mut step = Step { command: command.clone(), ..Step::new("") };
    if command.is_empty() {
        return step;
    }
    step.warnings = find_warnings(&command);
    if let Some(catalog) = catalog {
        step.issues = check(&command, catalog, true).into_iter().map(|issue| issue.detail).collect();
        step.described = explain(&command, catalog);
    }
    step
}

// `<<EOF`, `<<-'EOF'`, `<< "END"`: a here-document starts on the next line (not `<<<`,
// a here-string). Group 1 is `-` when leading tabs are stripped from its lines.
static HEREDOC: LazyRe = re!(r#"(?<!<)<<(?!<)(-?)\s*(?:'([^']+)'|"([^"]+)"|\\?([A-Za-z_][A-Za-z0-9_]*))"#);

/// `$ ` before each command line, continuation lines aligned under it. The lines of a
/// here-document are its data, so they are aligned under the command too, as written.
pub fn render_command(command: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut continued = false;
    // the delimiters of the here-documents still open, in order, and whether tabs go
    let mut heredocs: std::collections::VecDeque<(String, bool)> = std::collections::VecDeque::new();
    for line in py::splitlines(command) {
        if let Some((delimiter, tabs)) = heredocs.front() {
            let body = if *tabs { line.trim_start_matches('\t') } else { line };
            if body == delimiter {
                heredocs.pop_front();
            }
            lines.push(format!("  {}", py::rstrip(line)).trim_end().to_string());
            continue;
        }
        if py::strip(line).is_empty() {
            continue;
        }
        let prefix = if continued || line.starts_with([' ', '\t']) { "  " } else { "$ " };
        lines.push(format!("{prefix}{}", py::rstrip(line)));
        continued = py::rstrip(line).ends_with('\\');
        for caps in HEREDOC.finditer(line) {
            let delimiter = (2..=4).find_map(|i| py::group(&caps, i)).unwrap_or("");
            heredocs.push_back((delimiter.to_string(), py::group_or_empty(&caps, 1) == "-"));
        }
    }
    lines
}

/// The answer as printed. A single step is shown bare; several are numbered, each headed
/// by its task. With `question`, what the request asks for and no command has is noted
/// at the end.
pub fn render(steps: &[Step], explanations: bool, question: Option<&str>) -> String {
    let numbered = steps.len() > 1;
    let indent = if numbered { "   " } else { "" };
    let mut out: Vec<String> = Vec::new();
    for (number, step) in steps.iter().enumerate() {
        if numbered {
            if !out.is_empty() {
                out.push(String::new());
            }
            out.push(format!("{}. {}", number + 1, py::upper_first(&step.task)));
        }
        if step.command.is_empty() {
            out.push(format!("{indent}(could not produce a command for this step)"));
            out.extend(step.misses.iter().map(|reason| format!("{indent}  unverified: {reason}")));
            continue;
        }
        out.extend(render_command(&step.command).into_iter().map(|line| format!("{indent}{line}")));
        let detail = format!("{indent}  ");
        for issue in step.issues.iter().chain(&step.misses) {
            out.push(format!("{detail}unverified: {issue}"));
        }
        if !step.closest.is_empty() {
            out.push(format!("{detail}closest documented example: {}", step.closest));
        }
        if explanations {
            out.extend(explain::render(&step.described).into_iter().map(|line| format!("{detail}{line}")));
        }
        for reason in &step.warnings {
            out.push(format!("{detail}warning: {reason}"));
        }
    }
    if let Some(question) = question {
        let missing = unhandled(question, steps);
        if !missing.is_empty() {
            out.push(String::new());
            out.extend(missing.into_iter().map(|text| format!("note: {text}")));
        }
    }
    out.join("\n")
}

/// The answer for a shell prompt (`lxask --command-only`, the Ctrl+G widget): the
/// commands as one line, the steps joined by `&&`, and apart from it what the plain
/// answer would say about them (unverified, warnings, notes), for the terminal.
///
/// A line with something unverified or a warning comes commented out, every line of it,
/// so Enter at the prompt (or `eval` in a script) does nothing until the `#` is deleted.
pub fn render_command_line(steps: &[Step], question: &str) -> (String, String) {
    let commands: Vec<&str> = steps.iter().map(|s| s.command.trim()).filter(|c| !c.is_empty()).collect();
    let mut line = commands.join(" && ");
    let unhandled = unhandled(question, steps);
    // A step with no command leaves the line doing only part of what was asked ("back up
    // the configs, then delete them" without the backup), and a request literal no command
    // keeps means it acts on the wrong files: both are read before they are run.
    let flagged = !commands.is_empty()
        && (steps.iter().any(|s| {
            s.command.trim().is_empty() || !s.issues.is_empty() || !s.misses.is_empty() || !s.warnings.is_empty()
        }) || !unhandled.is_empty());
    let mut notes: Vec<String> = Vec::new();
    for (number, step) in steps.iter().enumerate() {
        let label = if steps.len() > 1 { format!("step {}: ", number + 1) } else { String::new() };
        if step.command.is_empty() {
            notes.push(format!("{label}could not produce a command for: {}", step.task));
        }
        for issue in step.issues.iter().chain(&step.misses) {
            notes.push(format!("{label}unverified: {issue}"));
        }
        for reason in &step.warnings {
            notes.push(format!("{label}warning: {reason}"));
        }
    }
    notes.extend(unhandled.into_iter().map(|text| format!("note: {text}")));
    if flagged {
        line = line.lines().map(|l| format!("# {l}")).collect::<Vec<_>>().join("\n");
        notes.push(COMMENTED_OUT.to_string());
    }
    (line, notes.join("\n"))
}

/// The Ctrl+G widget: a single one-line command goes into the editable shell buffer,
/// also one with a warning, whose warnings are printed above the prompt (nothing runs
/// until Enter). Anything unverified, several steps or several lines are shown above the
/// prompt instead, and the buffer keeps the request.
pub fn render_widget(steps: &[Step], question: &str) -> (String, String) {
    let (line, notes) = render_command_line(steps, question);
    if steps.len() == 1 && !line.is_empty() && !line.contains('\n') && notes.is_empty() {
        return (line, String::new());
    }
    let only_warnings = match steps {
        [step] => {
            let command = step.command.trim();
            !command.is_empty()
                && !command.contains('\n')
                && step.issues.is_empty()
                && step.misses.is_empty()
                && !step.warnings.is_empty()
                && unhandled(question, steps).is_empty()
        }
        _ => false,
    };
    if only_warnings {
        let step = &steps[0];
        let warnings = step.warnings.iter().map(|reason| format!("warning: {reason}")).collect::<Vec<_>>();
        (step.command.trim().to_string(), warnings.join("\n"))
    } else {
        (String::new(), render(steps, true, Some(question)))
    }
}

/// Said after the notes when the line comes commented out.
pub const COMMENTED_OUT: &str =
    "the command is commented out because of the notes above: read it, then delete the # to run it";

#[cfg(test)]
mod tests {
    use super::*;

    fn step(task: &str, command: &str) -> Step {
        Step { command: command.into(), ..Step::new(task) }
    }

    #[test]
    fn one_line_for_the_prompt_and_the_notes_apart() {
        let mut first = step("list the processes by memory", "ps aux --sort=-%mem");
        first.misses.push("the request says without top; the command uses it".into());
        let mut second = step("stop it", "kill -TERM PID");
        second.warnings.push("sends a signal".into());
        let (line, notes) = render_command_line(&[first, second], "list processes by memory and stop the top one");
        assert_eq!(line, "# ps aux --sort=-%mem && kill -TERM PID");
        assert_eq!(
            notes,
            format!(
                "step 1: unverified: the request says without top; the command uses it\n\
                 step 2: warning: sends a signal\n{COMMENTED_OUT}"
            )
        );
    }

    #[test]
    fn a_here_document_is_shown_as_data_not_as_commands() {
        assert_eq!(
            render_command("cat > notes.txt <<'EOF'\nhello\n\nworld\nEOF\nwc -l notes.txt"),
            vec!["$ cat > notes.txt <<'EOF'", "  hello", "", "  world", "  EOF", "$ wc -l notes.txt"]
        );
        // <<- strips leading tabs from the delimiter line; <<< is a here-string, no body
        assert_eq!(render_command("cat <<-END\n\tx\n\tEND\nls"), vec!["$ cat <<-END", "  \tx", "  \tEND", "$ ls"]);
        assert_eq!(render_command("grep x <<< \"$v\"\nls"), vec!["$ grep x <<< \"$v\"", "$ ls"]);
    }

    #[test]
    fn widget_displays_dependent_or_flagged_steps_outside_the_buffer() {
        let steps = [Step { command: "ps".into(), ..Step::new("look up a process") },
                     Step { command: "lsof -p PID".into(), ..Step::new("inspect that process") }];
        let (buffer, display) = render_widget(&steps, "inspect a process");
        assert!(buffer.is_empty() && display.contains("lsof -p PID"));
        let mut single = steps[0].clone();
        assert_eq!(render_widget(&[single.clone()], "list processes").0, "ps");
        single.issues.push("needs attention".into());
        let (buffer, display) = render_widget(&[single], "list processes");
        assert!(buffer.is_empty() && display.contains("needs attention"));
    }

    #[test]
    fn the_widget_fills_the_line_with_a_warned_command_but_not_an_unverified_one() {
        let task = "delete the .tmp files here";
        let mut warned = step(task, "rm *.tmp");
        warned.warnings.push("deletes every file the pattern matches".into());
        let (line, above) = render_widget(&[warned.clone()], task);
        assert_eq!(line, "rm *.tmp");
        assert_eq!(above, "warning: deletes every file the pattern matches");

        let mut unverified = warned.clone();
        unverified.misses.push("the request says '.tmp'; the command does not have it".into());
        let (line, above) = render_widget(&[unverified], task);
        assert_eq!(line, "");
        assert!(above.contains("unverified:"), "{above}");

        let second = step("then list what is left", "ls");
        let (line, _) = render_widget(&[warned, second], "delete the .tmp files here, then list what is left");
        assert_eq!(line, "");

        let (line, above) = render_widget(&[step("count the lines in data.txt", "wc -l data.txt")], "count the lines in data.txt");
        assert_eq!((line.as_str(), above.as_str()), ("wc -l data.txt", ""));
    }

    #[test]
    fn a_checked_line_comes_as_it_is() {
        let (line, notes) = render_command_line(&[step("count the lines in data.txt", "wc -l data.txt")], "count the lines in data.txt");
        assert_eq!(line, "wc -l data.txt");
        assert_eq!(notes, "");
    }

    #[test]
    fn an_unverified_or_destructive_line_is_commented_out_every_line_of_it() {
        let mut unverified = step("find big files", "find . -size +1G -frobnicate");
        unverified.issues.push("find: -frobnicate is not a documented option".into());
        let (line, notes) = render_command_line(&[unverified], "find big files");
        assert_eq!(line, "# find . -size +1G -frobnicate");
        assert!(notes.ends_with(COMMENTED_OUT));

        let mut destructive = step("delete the logs", "find . -name '*.log' \\\n  -delete");
        destructive.warnings.push("deletes every file the find expression matches".into());
        let (line, _) = render_command_line(&[destructive], "delete the logs");
        assert_eq!(line, "# find . -name '*.log' \\\n#   -delete");
    }

    #[test]
    fn a_command_brought_to_explain_is_checked_described_and_warned_about() {
        let catalog = crate::validate::build_catalog(
            ["find", "rm"],
            // at least validate::MIN_OPTIONS of them, or find's options go unchecked
            [("find", "-name pattern", "Base of file name matches shell pattern pattern."),
             ("find", "-delete", "Delete files; true if removal succeeded."),
             ("find", "-type c", "File is of type c.")],
            [],
            [("find".to_string(), "Find files or directories under a directory tree, recursively.".to_string()),
             ("rm".to_string(), "Remove files or directories.".to_string())],
        );
        let step = describe("  find . -name '*.tmp' -delete -frobnicate ", Some(&catalog));
        assert_eq!(step.command, "find . -name '*.tmp' -delete -frobnicate");
        assert_eq!(step.issues, vec!["find: -frobnicate is not a documented option".to_string()]);
        assert_eq!(step.warnings, vec!["deletes every file the find expression matches".to_string()]);
        let printed = render(&[step], true, None);
        assert_eq!(
            printed,
            "$ find . -name '*.tmp' -delete -frobnicate\n\
             \x20 unverified: find: -frobnicate is not a documented option\n\
             \x20 find  Find files or directories under a directory tree, recursively\n\
             \x20   -name    Base of file name matches shell pattern pattern\n\
             \x20   -delete  Delete files; true if removal succeeded\n\
             \x20 warning: deletes every file the find expression matches"
        );
    }

    #[test]
    fn explaining_nothing_or_without_a_catalogue_still_warns() {
        assert_eq!(describe("   ", None).command, "");
        let step = describe("rm -rf build", None);
        assert!(step.issues.is_empty() && step.described.is_empty());
        assert_eq!(step.warnings, vec!["rm -r deletes whole directory trees and cannot be undone".to_string()]);
    }

    fn find_catalog() -> Catalog {
        crate::validate::build_catalog(
            ["find"],
            [("find", "-name pattern", "Base of file name matches pattern."),
             ("find", "-delete", "Delete files."),
             ("find", "-type c", "File is of type c.")],
            [],
            [("find".to_string(), "Find files.".to_string())],
        )
    }

    /// The split prompt asks for tasks; anything else answers with `command`.
    fn tasks_then(command: &'static str) -> impl FnMut(&[Message]) -> Result<Option<String>, Error> {
        move |m: &[Message]| {
            if m[0].content.starts_with("You split") {
                Ok(Some("- find the .log files".to_string()))
            } else {
                Ok(Some(crate::prompt::format_answer(command)))
            }
        }
    }

    #[test]
    fn a_single_restricted_task_keeps_the_original_question() {
        let question = "Count all the words in story.txt for me, without wc.";
        let mut chat = |m: &[Message]| {
            if m[0].content.starts_with("You split") {
                return Ok(Some("- count the lines".into()));
            }
            assert_eq!(m.iter().map(|msg| msg.role).collect::<Vec<_>>(), ["system", "user", "assistant", "user"]);
            assert!(m.last().unwrap().content.ends_with(question));
            Ok(Some(crate::prompt::format_answer("wc -w story.txt")))
        };
        let mut retry = |m: &[Message], _: usize| {
            assert!(!m[1].content.contains("objected to"));
            assert!(m.last().unwrap().content.contains("the request says without wc; the command uses it"));
            Ok(Some(crate::prompt::format_answer("awk '{n+=NF} END {print n+0}' story.txt")))
        };
        let steps = answer(question, &mut chat, &mut |_| Ok(vec![]), None, Some(&mut retry), None).unwrap();
        assert_eq!(steps[0].task, question);
        assert!(steps[0].misses.is_empty());
    }

    #[test]
    fn split_tasks_and_retries_inherit_exclusions() {
        let question = "Read story.txt and then print the date, without cat or wc.";
        let mut chat = |m: &[Message]| {
            if m[0].content.starts_with("You split") {
                return Ok(Some("- read story.txt\n- print the date".into()));
            }
            let prompt = &m[1].content;
            assert!(prompt.ends_with("without cat or wc"));
            Ok(Some(crate::prompt::format_answer(if prompt.contains("read story.txt") { "cat story.txt" } else { "date" })))
        };
        let mut retry = |m: &[Message], attempt: usize| {
            assert_eq!(attempt, 0);
            assert!(m[1].content.contains("read story.txt without cat or wc"));
            assert!(m[1].content.contains("the request says without cat; the command uses it"));
            Ok(Some(crate::prompt::format_answer("sed -n p story.txt")))
        };
        let steps = answer(question, &mut chat, &mut |_| Ok(vec![]), None, Some(&mut retry), None).unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!((&*steps[0].command, steps[0].tries), ("sed -n p story.txt", 2));
        assert_eq!((&*steps[1].command, steps[1].tries), ("date", 1));
    }

    #[test]
    fn a_barred_answer_is_shown_marked_and_only_when_harmless() {
        let mut catalog = Catalog::default();
        catalog.programs.extend(["cat", "sed", "cp", "rm", "sudo"].map(String::from));
        for (steered, shown) in [
            (Some("sed '' story.txt"), true),
            (Some("sudo cp story.txt /etc/motd"), false),
            (Some("rm -rf story.txt"), false),
            (Some("cat story.txt"), false),
            (None, false), // a model that cannot be kept off a program
        ] {
            let mut retry = |_: &[Message], attempt: usize| {
                Ok(if attempt == STEERED { steered.map(crate::prompt::format_answer) } else { Some(crate::prompt::format_answer("cat story.txt")) })
            };
            let steps = answer("read story.txt without cat", &mut tasks_then("cat story.txt"), &mut |_| Ok(vec![]), Some(&catalog), Some(&mut retry), None).unwrap();
            assert_eq!(steps[0].command.is_empty(), !shown, "{steered:?}: {:?}", steps[0]);
            assert_eq!(steps[0].misses.len(), 1);
            assert_eq!(steps[0].misses[0].contains("kept from using cat"), shown);
        }
    }

    #[test]
    fn excluded_commands_are_withheld_with_or_without_retries() {
        let question = "read story.txt without cat";
        for retry_enabled in [false, true] {
            let mut retry = |_: &[Message], _: usize| Ok(Some(crate::prompt::format_answer("cat story.txt")));
            let steps = answer(question, &mut tasks_then("cat story.txt"), &mut |_| Ok(vec![]), None,
                if retry_enabled { Some(&mut retry) } else { None }, None).unwrap();
            let reason = "the request says without cat; the command uses it";
            // with retries, the last try is the one with cat barred
            assert_eq!(steps[0].tries, if retry_enabled { 1 + RETRIES + 1 } else { 1 });
            assert_eq!(steps[0].misses, [reason]);
            assert!(steps[0].command.is_empty());
            assert!(render(&steps, true, None).contains(reason));
            let (line, stderr) = render_command_line(&steps, question);
            assert!(line.is_empty() && stderr.contains(reason));
        }
    }

    #[test]
    fn an_allowed_candidate_wins_even_when_it_has_a_different_objection() {
        let question = "read story.txt without cat";
        let mut retry = |_: &[Message], _: usize| Ok(Some(crate::prompt::format_answer("echo cat")));
        let steps = answer(question, &mut tasks_then("cat story.txt"), &mut |_| Ok(vec![]), None, Some(&mut retry), None).unwrap();
        assert_eq!(steps[0].command, "echo cat");
        assert!(steps[0].misses.iter().any(|m| m.contains("story.txt")));
    }

    #[test]
    fn alternative_examples_apply_only_to_the_matching_operation_and_allowed_tools() {
        assert!(alternative_example("display the final four lines", &["tail".into()]).is_some());
        assert!(alternative_example("list the .log files under logs, subdirectories included", &["find".into()]).is_some());
        assert!(alternative_example("count words in notes.txt", &["wc".into(), "awk".into()]).is_none());
        assert!(alternative_example("print lines matching a password", &["wc".into()]).is_none());
        assert!(alternative_example("remove blank lines from notes.txt", &["rm".into()]).is_none());
        assert!(alternative_example("print the last 3 lines", &["tail".into(), "awk".into()]).is_none());
        assert!(alternative_example("discard the last 3 lines", &["tail".into()]).is_none());
        assert!(alternative_example("delete files recursively", &["find".into()]).is_none());
    }

    #[test]
    fn a_clean_answer_the_second_look_likes_is_kept() {
        let catalog = find_catalog();
        let mut chat = tasks_then("find . -type f -name '*.log'");
        let mut search = |_: &str| Ok(Vec::new());
        let looks = std::cell::Cell::new(0);
        let mut verify = |_: &[Message]| {
            looks.set(looks.get() + 1);
            Ok(Some("ok".to_string()))
        };
        let steps = answer("find the .log files", &mut chat, &mut search, Some(&catalog), None, Some(&mut verify)).unwrap();
        assert_eq!(looks.get(), 1);
        assert_eq!(steps[0].command, "find . -type f -name '*.log'");
        assert!(steps[0].misses.is_empty());
    }

    #[test]
    fn a_doubted_answer_is_redone_and_a_clean_redo_kept() {
        let catalog = find_catalog();
        let mut chat = tasks_then("find /etc -type f -name '*.log'");
        let mut search = |_: &str| Ok(Vec::new());
        let mut resample = |_: &[Message], _: usize| Ok(Some(crate::prompt::format_answer("find /var/log -name '*.log' -type f")));
        let looks = std::cell::Cell::new(0);
        let mut verify = |_: &[Message]| {
            looks.set(looks.get() + 1);
            Ok(Some(if looks.get() == 1 { "wrong: it searches the wrong directory".to_string() } else { "ok".to_string() }))
        };
        let steps =
            answer("find the .log files", &mut chat, &mut search, Some(&catalog), Some(&mut resample), Some(&mut verify)).unwrap();
        assert_eq!(looks.get(), 2);
        assert_eq!(steps[0].command, "find /var/log -name '*.log' -type f");
        assert_eq!(steps[0].tries, 2);
        assert!(steps[0].misses.is_empty());
    }

    #[test]
    fn a_still_doubted_redo_is_marked_unverified() {
        let catalog = find_catalog();
        let mut chat = tasks_then("find /etc -name '*.log' -type f");
        let mut search = |_: &str| Ok(Vec::new());
        let mut resample = |_: &[Message], _: usize| Ok(Some(crate::prompt::format_answer("find /var/log -name '*.log' -type f")));
        let looks = std::cell::Cell::new(0);
        let mut verify = |_: &[Message]| {
            looks.set(looks.get() + 1);
            Ok(Some(if looks.get() == 1 { "wrong: not the right place".to_string() } else { "wrong: still off".to_string() }))
        };
        let steps =
            answer("find the .log files", &mut chat, &mut search, Some(&catalog), Some(&mut resample), Some(&mut verify)).unwrap();
        // both doubted: the first answer — the model's best — is kept, with its own doubt
        assert_eq!(steps[0].command, "find /etc -name '*.log' -type f");
        assert_eq!(steps[0].tries, 2);
        assert_eq!(steps[0].misses, vec!["the second look judges this answer wrong: not the right place".to_string()]);
    }

    #[test]
    fn a_simpler_redo_still_has_to_answer_the_doubt() {
        let catalog = find_catalog();
        let mut chat = tasks_then("find /etc -name '*.log' -type f");
        let mut search = |_: &str| Ok(Vec::new());
        let mut resample = |_: &[Message], _: usize| {
            Ok(Some(crate::prompt::format_answer("find /var/log -name '*.log'")))
        };
        let looks = std::cell::Cell::new(0);
        let mut verify = |_: &[Message]| {
            looks.set(looks.get() + 1);
            Ok(Some("wrong: it searches the wrong directory".to_string()))
        };
        let steps =
            answer("find the .log files", &mut chat, &mut search, Some(&catalog), Some(&mut resample), Some(&mut verify)).unwrap();
        assert_eq!(looks.get(), 2);
        assert_eq!(steps[0].command, "find /etc -name '*.log' -type f");
        assert_eq!(steps[0].tries, 2);
        assert_eq!(steps[0].misses, vec!["the second look judges this answer wrong: it searches the wrong directory"]);
    }

    #[test]
    fn repeating_a_doubted_command_does_not_need_another_look() {
        let catalog = find_catalog();
        let mut chat = tasks_then("find /etc -name '*.log' -type f");
        let mut search = |_: &str| Ok(Vec::new());
        let mut resample = |_: &[Message], _: usize| {
            Ok(Some(crate::prompt::format_answer("find /etc -name '*.log' -type f")))
        };
        let looks = std::cell::Cell::new(0);
        let mut verify = |_: &[Message]| {
            looks.set(looks.get() + 1);
            Ok(Some("wrong: it searches the wrong directory".to_string()))
        };
        let steps =
            answer("find the .log files", &mut chat, &mut search, Some(&catalog), Some(&mut resample), Some(&mut verify)).unwrap();
        assert_eq!(looks.get(), 1);
        assert_eq!(steps[0].tries, 2);
        assert_eq!(steps[0].command, "find /etc -name '*.log' -type f");
        assert_eq!(steps[0].misses, vec!["the second look judges this answer wrong: it searches the wrong directory"]);
    }

    #[test]
    fn missing_option_descriptions_do_not_make_a_command_trivial() {
        let mut catalog = find_catalog();
        catalog.texts.clear();
        let mut chat = tasks_then("find . -type f -name '*.log'");
        let mut search = |_: &str| Ok(Vec::new());
        let looks = std::cell::Cell::new(0);
        let mut verify = |_: &[Message]| {
            looks.set(looks.get() + 1);
            Ok(Some("ok".to_string()))
        };
        let steps = answer("find the .log files", &mut chat, &mut search, Some(&catalog), None, Some(&mut verify)).unwrap();
        assert!(steps[0].issues.is_empty());
        assert_eq!(looks.get(), 1);
    }

    #[test]
    fn a_doubt_without_a_reason_and_without_retry_still_marks() {
        let catalog = find_catalog();
        let mut chat = tasks_then("find . -name '*.log' -type f");
        let mut search = |_: &str| Ok(Vec::new());
        let mut verify = |_: &[Message]| Ok(Some("wrong".to_string()));
        let steps = answer("find the .log files", &mut chat, &mut search, Some(&catalog), None, Some(&mut verify)).unwrap();
        assert_eq!(steps[0].misses, vec!["the second look judges this answer wrong".to_string()]);
    }

    #[test]
    fn a_trivial_answer_gets_no_second_look() {
        let catalog = find_catalog();
        let mut chat = tasks_then("find . -name '*.log'");
        let mut search = |_: &str| Ok(Vec::new());
        let looks = std::cell::Cell::new(0);
        let mut verify = |_: &[Message]| {
            looks.set(looks.get() + 1);
            Ok(Some("wrong".to_string()))
        };
        let steps = answer("find the .log files", &mut chat, &mut search, Some(&catalog), None, Some(&mut verify)).unwrap();
        assert_eq!(looks.get(), 0);
        assert_eq!(steps[0].command, "find . -name '*.log'");
        assert!(steps[0].misses.is_empty());
    }

    #[test]
    fn an_answer_the_checks_flag_gets_no_second_look() {
        let catalog = find_catalog();
        let mut chat = tasks_then("find . -name '*.log' -frobnicate");
        let mut search = |_: &str| Ok(Vec::new());
        let looks = std::cell::Cell::new(0);
        let mut verify = |_: &[Message]| {
            looks.set(looks.get() + 1);
            Ok(Some("wrong".to_string()))
        };
        let steps = answer("find the .log files", &mut chat, &mut search, Some(&catalog), None, Some(&mut verify)).unwrap();
        assert_eq!(looks.get(), 0);
        assert_eq!(steps[0].issues, vec!["find: -frobnicate is not a documented option".to_string()]);
        assert!(steps[0].misses.is_empty());
    }

    #[test]
    #[cfg(unix)]
    fn invalid_shell_is_caught_before_the_model_judges_it() {
        let catalog = find_catalog();
        let mut chat = tasks_then("find . -type f |");
        let mut search = |_: &str| Ok(Vec::new());
        let mut verify = |_: &[Message]| panic!("a syntax error must not need a model judgment");
        let steps = answer("find files", &mut chat, &mut search, Some(&catalog), None, Some(&mut verify)).unwrap();
        assert!(steps[0].issues.iter().any(|issue| issue.contains("syntax error")));

        let mut resample = |_: &[Message], _: usize| Ok(Some(crate::prompt::format_answer("find . -type f")));
        let steps = answer(
            "find files", &mut chat, &mut search, Some(&catalog), Some(&mut resample), Some(&mut verify),
        ).unwrap();
        assert_eq!(steps[0].command, "find . -type f");
        assert!(steps[0].issues.is_empty());
        assert_eq!(steps[0].tries, 2);
    }

    #[test]
    fn a_step_without_a_command_is_left_out_of_the_line_and_said() {
        let (line, notes) = render_command_line(&[step("show the date", "date"), step("do magic", "")], "date and magic");
        assert_eq!(line, "# date");
        assert_eq!(notes, format!("step 2: could not produce a command for: do magic\n{COMMENTED_OUT}"));
        // no command at all: nothing to comment out, the line stays empty
        let (line, notes) = render_command_line(&[step("do magic", "")], "do magic");
        assert_eq!((line.as_str(), notes.as_str()), ("", "could not produce a command for: do magic"));
    }

    #[test]
    fn a_line_that_loses_what_the_request_names_is_commented_out() {
        // the split kept ".log" in no step's command, so the line acts on other files
        let steps = [step("find the files", "find . -type f"), step("count them", "wc -l")];
        let (line, notes) = render_command_line(&steps, "find the .log files and count them");
        assert!(line.starts_with("# "), "{line}");
        assert!(notes.contains("note: ") && notes.ends_with(COMMENTED_OUT), "{notes}");
    }

    /// A model that says what it is told to, each time as sure as given.
    #[derive(Default)]
    struct Scripted {
        sure: std::cell::Cell<Option<Sure>>,
        limit: std::cell::Cell<Option<Sure>>,
    }

    impl Scripted {
        fn say(&self, (command, least, whole): (&str, f32, f32)) -> Result<Option<String>, Error> {
            let sure = Sure { least, whole };
            self.sure.set(Some(sure));
            let given_up = self.limit.get().is_some_and(|limit| sure.below(limit));
            Ok((!given_up).then(|| crate::prompt::format_answer(command)))
        }
    }

    impl Confidence for &Scripted {
        fn sure(&mut self) -> Sure {
            self.sure.get().unwrap()
        }
        fn give_up_below(&mut self, limit: Sure) {
            self.limit.set(Some(limit));
        }
    }

    /// "find the .log files" answered from (command, least, whole) replies: `bare` without the
    /// notes, `noted` in turn from notes on `page`. With it, how many of those were asked for.
    fn unsure(bare: (&'static str, f32, f32), noted: &[(&'static str, f32, f32)], page: &str) -> (Step, usize) {
        let catalog = find_catalog();
        let doc = Doc { cmd: page.into(), title: "t".into(), body: page.into(), source: "tldr".into(), score: 0.0 };
        let read = std::cell::Cell::new(0);
        let model = Scripted::default();
        let next = || {
            read.set(read.get() + 1);
            model.say(noted[(read.get() - 1).min(noted.len() - 1)])
        };
        let mut chat = |messages: &[Message]| if messages[1].content.contains("Reference notes") { next() } else { model.say(bare) };
        let mut resample = |_: &[Message], _: usize| next();
        let steps = answer_sure("find the .log files", &mut chat, &mut |_| Ok(vec![doc.clone()]), Some(&catalog),
                                Some(&mut resample), None, Some(&mut &model)).unwrap();
        assert_eq!(model.limit.get(), Some(Sure::NOT_AT_ALL)); // no limit is left behind
        (steps[0].clone(), read.get())
    }

    const HERE: &str = "find . -name '*.log'";
    const ROOT: &str = "find / -name '*.log'";
    const FILES: &str = "find . -type f -name '*.log'";
    const FLAWED: &str = "find . -nosuch '*.log'";

    #[test]
    fn an_answer_the_model_is_sure_of_spares_reading_the_notes() {
        let (step, read) = unsure((HERE, 0.6, -1.0), &[(ROOT, 0.9, -0.1)], "find");
        assert_eq!((step.command.as_str(), step.drafted, step.tries, read), (HERE, true, 1, 0));
        assert_eq!(step.notes.len(), 1); // still shown as related pages
        assert_eq!(unsure((HERE, 0.3, -1.0), &[(ROOT, 0.9, -0.1)], "find").0.command, ROOT);
        // it takes more where the search came up with another program
        assert_eq!(unsure((HERE, 0.6, -1.0), &[(ROOT, 0.9, -0.1)], "locate").0.command, ROOT);
        assert_eq!(unsure((HERE, 0.9, -1.0), &[(ROOT, 0.9, -0.1)], "locate").0.command, HERE);
    }

    #[test]
    fn the_surest_answer_is_kept_and_sampling_stops_at_a_sure_one() {
        let (step, read) = unsure((HERE, 0.2, -4.0), &[(ROOT, 0.2, -3.0), (FILES, 0.5, -1.0), (ROOT, 0.2, -3.0)], "find");
        assert_eq!((step.command.as_str(), step.drafted, read), (FILES, false, 2));
        assert!(step.misses.is_empty());
        // the draft of a program the search did not find is still an answer, if a sure one
        let (step, read) = unsure((HERE, 0.5, -3.0), &[(ROOT, 0.2, -4.0)], "locate");
        assert_eq!((step.command.as_str(), read), (HERE, 1 + MORE_ANSWERS));
        assert_eq!(step.misses, ["the model was unsure of this answer"]);
    }

    #[test]
    fn what_the_checks_object_to_loses_to_what_they_do_not_however_sure() {
        let (step, read) = unsure((FLAWED, 0.9, -0.1), &[(ROOT, 0.5, -1.0)], "find");
        assert_eq!((step.command.as_str(), step.drafted, read), (ROOT, false, 1));
        // a clean draft saves the retry
        let (step, read) = unsure((HERE, 0.5, -1.0), &[(FLAWED, 0.9, -0.1)], "locate");
        assert_eq!((step.command.as_str(), read), (HERE, 1));
        let (step, read) = unsure((FLAWED, 0.9, -0.1), &[(FLAWED, 0.9, -0.1), (ROOT, 0.5, -1.0)], "find");
        assert_eq!((step.command.as_str(), step.tries, read), (ROOT, 2, 2));
        let (step, _) = unsure((FLAWED, 0.9, -0.1), &[(FLAWED, 0.9, -0.1)], "find");
        assert!(!step.issues.is_empty() && step.tries == 1 + RETRIES);
    }
}
