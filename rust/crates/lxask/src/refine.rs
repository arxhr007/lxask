//! One complete, successful ordinary request per terminal. Only the client owns it.
use crate::{config, feedback};
use lxask_core::constraints::{forbidden, requirements, Requirement};
use lxask_core::prompt::Message;
use serde_json::{json, Value};
use std::path::PathBuf;

fn session_file() -> Option<PathBuf> {
    let key = if let Ok(id) = std::env::var("LXASK_SESSION") {
        if id.is_empty()
            || id.len() > 96
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return None;
        }
        format!("named-{id}")
    } else {
        let _tty = std::fs::File::open("/dev/tty").ok()?;
        let sid = unsafe { libc::getsid(0) };
        if sid < 1 {
            return None;
        }
        #[cfg(target_os = "linux")]
        {
            let stat = std::fs::read_to_string(format!("/proc/{sid}/stat")).ok()?;
            let start = stat.rsplit_once(") ")?.1.split_whitespace().nth(19)?;
            let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
            format!("tty-{}-{sid}-{start}", boot.trim())
        }
        #[cfg(not(target_os = "linux"))]
        {
            // A login session ID can be reused after a shell exits.
            let started = std::process::Command::new("ps")
                .args(["-p", &sid.to_string(), "-o", "lstart="])
                .env("LC_ALL", "C")
                .output()
                .ok()?;
            if !started.status.success() {
                return None;
            }
            let stamp: String = String::from_utf8(started.stdout)
                .ok()?
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .collect();
            if stamp.is_empty() {
                return None;
            }
            format!("tty-{sid}-{stamp}")
        }
    };
    Some(
        config::data_home()
            .join("sessions")
            .join(format!("{key}.json")),
    )
}

pub fn previous() -> Result<Value, &'static str> {
    if !config::history() {
        return Err("history is disabled; enable it and ask a question first");
    }
    let path =
        session_file().ok_or("no terminal session; set LXASK_SESSION to a short unique name")?;
    let data =
        std::fs::read(path).map_err(|_| "ask a question in this terminal before using --refine")?;
    serde_json::from_slice(&data)
        .map_err(|_| "could not read the previous turn; ask a new question")
}

pub fn remember(question: &str, steps: &[Value]) {
    if !config::history()
        || steps.is_empty()
        || steps
            .iter()
            .any(|s| s["command"].as_str().unwrap_or("").is_empty())
    {
        return;
    }
    if let Some(path) = session_file() {
        let commands: Vec<_> = steps.iter().map(|s| &s["command"]).collect();
        let _ = feedback::write_private(&path, &json!({"question":question, "commands":commands}));
    }
}

pub enum Revision {
    Request(String),
    Clarify(String),
}

pub fn revise(
    previous: &Value,
    edit: &str,
    rewrite: impl FnOnce(&[Message]) -> Result<Option<String>, lxask_core::Error>,
) -> Result<Revision, lxask_core::Error> {
    let original = previous["question"]
        .as_str()
        .ok_or("previous request is missing")?;
    let lower = edit.to_lowercase();
    let old = requirements(original);
    let changes = requirements(edit);
    for prefix in ["make that ", "change that to ", "replace that with "] {
        if let Some(value) = lower.strip_prefix(prefix) {
            let values = requirements(value);
            if let [(kind, literal, _)] = values.as_slice() {
                let matches: Vec<_> = old.iter().filter(|r| r.0 == *kind).collect();
                if let [target] = matches.as_slice() {
                    if literal.eq_ignore_ascii_case(value.trim())
                        && original.matches(&target.1).count() == 1
                    {
                        return Ok(Revision::Request(original.replacen(
                            &target.1,
                            edit[prefix.len()..].trim(),
                            1,
                        )));
                    }
                } else if matches.len() > 1 {
                    return Ok(Revision::Clarify(format!(
                        "Which {kind} should change to {value}?"
                    )));
                }
            }
        }
    }
    if [
        "without ",
        "only ",
        "newest first",
        "oldest first",
        "sort by ",
        "exclude ",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
        && !changes
            .iter()
            .any(|c| old.iter().any(|r| r.0 == c.0 && r.1 != c.1))
    {
        // A comma triggers the task splitter. A restriction qualifies the existing
        // task and should reach the generator as part of its instructions.
        let separator = if lower.starts_with("without ") {
            " "
        } else {
            ", "
        };
        return Ok(Revision::Request(format!("{original}{separator}{edit}")));
    }
    let messages = [
        Message { role: "system", content: "Rewrite the prior Linux task as one standalone request in English. Apply the edit, keeping unchanged paths, quantities, ordering and exclusions. Output one line starting REQUEST: followed by the complete revised task. If ambiguous, output ASK: followed by one clarifying question. Do not output shell commands.".into() },
        Message { role: "user", content: format!("Prior turn: {previous}\nEdit: {edit}") },
    ];
    let response = rewrite(&messages)?.unwrap_or_default();
    let line = response.trim();
    if let Some(ask) = line
        .strip_prefix("ASK:")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Ok(Revision::Clarify(ask.to_owned()));
    }
    if let Some(q) = line
        .strip_prefix("REQUEST:")
        .map(str::trim)
        .filter(|q| !q.is_empty() && !q.contains('\n'))
    {
        // Some models echo the prior-turn JSON shape after REQUEST:. Only the
        // question belongs in the next turn; commands are always regenerated.
        let object;
        let q = if q.starts_with('{') {
            object = serde_json::from_str::<Value>(q).unwrap_or(Value::Null);
            match object["question"].as_str().filter(|s| !s.trim().is_empty() && !s.contains('\n')) {
                Some(question) => question.trim(),
                None => return Ok(Revision::Clarify("What should the revised request say?".into())),
            }
        } else { q };
        let revised = requirements(q);
        let keeps = |r: &Requirement| {
            revised
                .iter()
                .any(|n| n.0 == r.0 && n.1.eq_ignore_ascii_case(&r.1))
        };
        let drops = old.iter().filter(|r| !keeps(r)).any(|r| {
            let explicitly_named = edit.contains(&r.1);
            let replaced = old.iter().filter(|o| o.0 == r.0).count() == 1
                && changes.iter().any(|c| c.0 == r.0);
            !explicitly_named && !replaced
        });
        let excluded = forbidden(q);
        if !drops
            && changes.iter().all(keeps)
            && forbidden(original)
                .iter()
                .chain(forbidden(edit).iter())
                .all(|p| excluded.contains(p))
        {
            return Ok(Revision::Request(q.to_owned()));
        }
    }
    Ok(Revision::Clarify(
        "Which detail should change, and what should its new value be?".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(q: &str, edit: &str, reply: &str) -> Revision {
        revise(&json!({"question":q, "commands":[]}), edit, |_| {
            Ok(Some(reply.into()))
        })
        .unwrap()
    }

    #[test]
    fn chained_edits_keep_the_path_filter_and_exclusion() {
        let q = "find files larger than 100 MB in ~/Downloads without sudo";
        let Revision::Request(add) = edit(q, "only .zip files, newest first", "") else {
            panic!()
        };
        let Revision::Request(replaced) = edit(&add, "make that 250 MB", "") else {
            panic!()
        };
        assert_eq!(replaced, "find files larger than 250 MB in ~/Downloads without sudo, only .zip files, newest first");
    }

    #[test]
    fn structured_rewrite_keeps_only_the_question() {
        let Revision::Request(q) = edit("sort sizes.txt", "ascending", r#"REQUEST: {"question":"sort sizes.txt ascending","commands":["ignored"]}"#) else { panic!() };
        assert_eq!(q, "sort sizes.txt ascending");
    }

    #[test]
    fn ambiguous_replacement_or_dropped_constraint_asks_back() {
        assert!(matches!(
            edit(
                "list files between 100 MB and 200 MB",
                "make that 300 MB",
                ""
            ),
            Revision::Clarify(_)
        ));
        assert!(matches!(
            edit(
                "count data.csv without wc",
                "show the result twice",
                "REQUEST: count data.csv twice"
            ),
            Revision::Clarify(_)
        ));
        assert!(matches!(
            edit("count data.csv", "change it", "ASK: Which file?"),
            Revision::Clarify(_)
        ));
    }
}
