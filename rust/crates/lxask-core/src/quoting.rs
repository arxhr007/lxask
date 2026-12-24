//! What quotes keep the shell from expanding: `zip -x '*$(date +%F)*'` leaves out files
//! named "$(date +%F)", not today's. The programs and options are real, so no other check
//! sees it, and the quotes the expansion needs are the one right fix. Text a program
//! evaluates itself (`awk '{print $NF}'`, `sh -c '...'`, an alias, a prompt) is left alone.

/// Programs that are given code, or text they expand later: there `$` in single quotes is right.
const EVALUATORS: &[&str] = &[
    "sh", "bash", "zsh", "dash", "ksh", "fish", "csh", "tcsh", "busybox", "awk", "gawk", "mawk", "nawk", "perl", "python", "python2",
    "python3", "ruby", "node", "php", "lua", "tclsh", "expect", "gnuplot", "jq", "yq", "xmlstarlet", "eval", "alias", "abbr", "trap",
    "ssh", "su", "runuser", "watch", "at", "batch", "crontab", "tmux", "screen", "parallel", "entr", "flock", "script", "envsubst",
    "make", "hyperfine", "psql", "mysql", "sqlite3", "mongosh", "bind", "complete", "fzf", "nix", "nix-shell", "pwsh", "bindkey",
];
/// Programs whose argument is a pattern or plain text: a variable or `~` in it may be meant as written.
const TEXT: &[&str] = &["grep", "egrep", "fgrep", "zgrep", "rg", "ag", "ack", "sed", "tr", "cut", "paste", "column", "sort", "echo", "printf", "git"];
/// Programs whose operands are files the shell has to list for them.
const TAKES_FILES: &[&str] = &[
    "rm", "ls", "cp", "mv", "cat", "head", "tail", "wc", "du", "stat", "chmod", "chown", "gzip", "gunzip", "touch", "md5sum", "sha256sum",
];
const TAKES_HOME: &[&str] = &["cd", "ls", "du", "find", "tree"];
const ENVIRONMENT: &[&str] = &["HOME", "USER", "PWD", "OLDPWD", "LOGNAME", "HOSTNAME", "SHELL", "TMPDIR"];

/// The simple command being read.
#[derive(Clone, Default)]
struct Reading {
    words: Vec<String>,
    /// the word so far, without its quotes
    word: String,
    in_word: bool,
}

impl Reading {
    fn end_word(&mut self) {
        if self.in_word {
            self.words.push(std::mem::take(&mut self.word));
            self.in_word = false;
        }
    }

    fn program(&self) -> &str {
        self.words
            .iter()
            .map(|word| base(word))
            .find(|word| !word.starts_with('-') && !assigns(word) && !crate::validate::WRAPPERS.contains(word) && *word != "do" && *word != "then")
            .unwrap_or("")
    }

    /// Whether what is quoted next is evaluated later, by a program or as a prompt.
    fn evaluated(&self) -> bool {
        if self.words.iter().any(|word| EVALUATORS.contains(&base(word)) || word == "--rsh" || word == "PS1") {
            return true;
        }
        let name = self.word.split('=').next().unwrap_or("");
        self.word.contains('=') && (name.starts_with("PS") || name.starts_with("PROMPT") || name.ends_with("COMMAND") || name.ends_with("CMD"))
    }
}

fn base(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn assigns(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(name_char))
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Where the `$(` or backtick at `at` ends (past its last character).
fn substitution(chars: &[char], at: usize) -> Option<usize> {
    if chars[at] == '`' {
        return (at + 1..chars.len()).find(|&i| chars[i] == '`').map(|i| i + 1);
    }
    let (mut depth, mut quote, mut i) = (0, None, at + 1);
    while i < chars.len() {
        match (quote, chars[i]) {
            (Some(open), c) if c == open => quote = None,
            (Some('\''), _) => {}
            (_, '\\') => i += 1,
            (Some(_), _) => {}
            (None, c @ ('\'' | '"')) => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Whether `text`, a substitution, runs something: `$(date +%F)`, not awk's `$(NF-1)`.
fn runs(text: &str) -> bool {
    let inner = text.trim_start_matches("$(").trim_start_matches('`').trim_start();
    inner.starts_with(|c: char| c.is_ascii_lowercase()) && inner.chars().find(|&c| !name_char(c) && !"-./".contains(c)).is_some_and(|c| " )`|".contains(c))
}

/// The variable named at `at` (a `$`), and where it ends.
fn variable(chars: &[char], at: usize) -> Option<(String, usize)> {
    let braced = chars.get(at + 1) == Some(&'{');
    let start = at + 1 + braced as usize;
    let end = (start..chars.len()).find(|&i| !name_char(chars[i])).unwrap_or(chars.len());
    if end == start || chars[start].is_ascii_digit() || (braced && chars.get(end) != Some(&'}')) {
        return None;
    }
    Some((chars[start..end].iter().collect(), end + braced as usize))
}

/// Whether `command` sets `name` itself.
fn sets(command: &str, name: &str) -> bool {
    let words: Vec<&str> = command.split(|c: char| c.is_whitespace() || ";(&|".contains(c)).collect();
    words.iter().any(|word| word.strip_prefix(name).is_some_and(|rest| rest.starts_with('=')))
        || words.windows(2).any(|pair| matches!(pair[0], "for" | "read" | "-r") && pair[1] == name)
}

/// Whether echoed text goes into a script or a settings file, or to a shell, which expands it later.
fn kept_for_later(rest: &str) -> bool {
    let rest = rest.split("&&").next().unwrap_or("").split(';').next().unwrap_or("");
    let Some(at) = rest.find(['>', '|']) else { return false };
    let sink = rest[at..].trim_start_matches(['>', '|', ' ']);
    let last = rest.split_whitespace().last().unwrap_or("").trim_matches(['"', '\'']);
    let to_program = rest[at..].starts_with('|') && !sink.trim_start_matches("sudo ").starts_with("tee");
    if to_program {
        return sink.split_whitespace().any(|word| EVALUATORS.contains(&base(word)));
    }
    !(last.ends_with(".log") || last.ends_with(".txt"))
}

/// Text that needs no quotes, once its globs may expand.
fn bare(text: &str) -> bool {
    text.chars().all(|c| c.is_alphanumeric() || "_./@%+,:-*?[]".contains(c))
}

/// `text` with its `*` outside the quotes and what needs them inside.
fn open_globs(text: &str, quote: char) -> String {
    if bare(text) {
        return text.to_string();
    }
    let mut out = String::new();
    for (i, part) in text.split('*').enumerate() {
        if i > 0 {
            out.push('*');
        }
        if bare(part) { out.push_str(part) } else { out.extend([quote.to_string(), part.to_string(), quote.to_string()]) }
    }
    out
}

/// What is in single quotes from `start`, in pieces (whether each has to expand, and its
/// text), and where it ends (past the quote). A substitution with single quotes of its own
/// (`'*$(date '+%F')*'`) is read as the one it was meant to be.
fn pieces(chars: &[char], start: usize, expands: &dyn Fn(&str) -> bool) -> Option<(Vec<(bool, String)>, usize)> {
    let mut found = Vec::new();
    let mut plain = String::new();
    let mut i = start;
    loop {
        let c = *chars.get(i)?;
        if c == '\'' {
            break;
        }
        let end = match c {
            _ if i > start && chars[i - 1] == '\\' => None,
            '$' if chars.get(i + 1) == Some(&'(') && chars.get(i + 2) != Some(&'(') => substitution(chars, i),
            '`' => substitution(chars, i),
            '$' => variable(chars, i).map(|(_, end)| end),
            _ => None,
        };
        // quotes inside come in pairs, or the substitution never was one
        let end = end.filter(|&end| chars[i..end].iter().filter(|&&c| c == '\'').count() % 2 == 0);
        match end.map(|end| (chars[i..end].iter().collect::<String>(), end)) {
            Some((text, end)) if expands(&text) => {
                found.push((false, std::mem::take(&mut plain)));
                found.push((true, text));
                i = end;
            }
            _ => {
                plain.push(c);
                i += 1;
            }
        }
    }
    found.push((false, plain));
    found.retain(|(expanded, text)| *expanded || !text.is_empty());
    Some((found, i + 1))
}

/// The pieces in quotes that let the marked ones expand and nothing else.
fn requoted(pieces: &[(bool, String)]) -> String {
    if pieces.iter().all(|(expanded, text)| *expanded || !text.contains(['"', '\\', '!', '`', '$'])) {
        return format!("\"{}\"", pieces.iter().map(|(_, text)| text.as_str()).collect::<String>());
    }
    pieces.iter().map(|(expanded, text)| if *expanded { format!("\"{text}\"") } else { format!("'{text}'") }).collect()
}

/// `command` with the quotes that kept the shell from expanding something changed to ones
/// that let it. What the task itself writes out (`find '$HOME' in the scripts`) is meant literally.
pub fn repair(command: &str, task: &str) -> String {
    if !command.contains(['\'', '"']) || command.contains("<<") {
        return command.to_string();
    }
    let chars: Vec<char> = command.chars().collect();
    let mut out = String::new();
    let mut outer: Vec<Reading> = Vec::new();
    let mut now = Reading::default();
    let mut ticks = None; // how deep the command in backticks being read is
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '`' if ticks == Some(outer.len()) => {
                ticks = None;
                now = outer.pop().unwrap_or_default();
                now.in_word = true;
            }
            '`' => {
                outer.push(std::mem::take(&mut now));
                ticks = Some(outer.len());
            }
            '\\' => {
                out.extend(&chars[i..(i + 2).min(chars.len())]);
                now.word.extend(chars.get(i + 1));
                now.in_word = true;
                i += 2;
                continue;
            }
            '\'' | '"' => {
                let Some((text, end)) = quoted(command, task, &chars, i, &now) else {
                    out.extend(&chars[i..]); // a quote left open is for the syntax check
                    return out;
                };
                out.push_str(&text);
                now.word.extend(&chars[i + 1..end - 1]);
                now.in_word = true;
                i = end;
                continue;
            }
            '(' => {
                outer.push(std::mem::take(&mut now));
            }
            ')' => {
                now = outer.pop().unwrap_or_default();
                now.in_word = true;
            }
            ';' | '|' | '&' | '\n' => now = Reading::default(),
            c if c.is_whitespace() => now.end_word(),
            c => {
                now.word.push(c);
                now.in_word = true;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// The quoted text that begins at `at`, repaired if it needs it, and where it ends.
fn quoted(command: &str, task: &str, chars: &[char], at: usize, now: &Reading) -> Option<(String, usize)> {
    let quote = chars[at];
    let end = if quote == '\'' {
        (at + 1..chars.len()).find(|&i| chars[i] == '\'')? + 1
    } else {
        let mut i = at + 1;
        while *chars.get(i)? != '"' {
            i = match chars[i] {
                '\\' => i + 2,
                '$' if chars.get(i + 1) == Some(&'(') => substitution(chars, i)?,
                _ => i + 1,
            };
        }
        i + 1
    };
    let raw: String = chars[at..end].iter().collect();
    let ansi = at > 0 && chars[at - 1] == '$'; // $'\t'
    if ansi || now.evaluated() {
        return Some((raw, end));
    }
    let inner: String = chars[at + 1..end - 1].iter().collect();
    let program = now.program();
    let starts = now.word.is_empty() || now.word.ends_with('=');

    // "~/logs": only an unquoted ~ is the home directory
    let is_home = inner.starts_with("~/") || (inner == "~" && TAKES_HOME.contains(&program));
    if starts && is_home && !TEXT.contains(&program) {
        let home = (true, "$HOME".to_string());
        let rest = inner[1..].to_string();
        let text = if quote == '"' { format!("\"$HOME{rest}\"") } else { requoted(&[home, (false, rest)]) };
        return Some((text, end));
    }
    // rm "logs/*.log": in quotes the * is a name with a star in it
    let last = now.words.last().map_or("", String::as_str);
    let pattern = matches!(last, "-I" | "--ignore" | "--hide" | "--exclude");
    if now.word.is_empty() && TAKES_FILES.contains(&program) && !pattern && inner.contains('*') && !inner.contains(['`', '\\']) && !inner.contains("$(")
        && !inner.contains("${") // "${path%/*}": the * is the expansion's own
        && !["literal", "named", "called"].iter().any(|word| task.contains(word))
        && chars.get(end).map_or(true, |c| c.is_whitespace() || ";|&)".contains(*c))
    {
        return Some((open_globs(&inner, quote), end));
    }
    if quote == '"' {
        return Some((raw, end));
    }

    let rest: String = chars[end..].iter().collect();
    if matches!(program, "echo" | "printf") && kept_for_later(&rest) {
        return Some((raw, end));
    }
    let expands = |text: &str| {
        if task.contains(text) {
            return false;
        }
        if text.starts_with("$(") || text.starts_with('`') {
            return runs(text);
        }
        let name = text.trim_matches(['$', '{', '}']);
        // CLEAN='find $HOME -name $1': a command kept to be run later
        if now.word.ends_with('=') && inner.contains(' ') {
            return false;
        }
        sets(command, name) || (ENVIRONMENT.contains(&name) && (!TEXT.contains(&program) || program == "echo"))
    };
    match pieces(chars, at + 1, &expands) {
        Some((found, end)) if found.iter().any(|(expanded, _)| *expanded) => Some((requoted(&found), end)),
        _ => Some((raw, end)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(cases: &[(&str, &str)]) {
        for (wrong, right) in cases {
            assert_eq!(repair(wrong, ""), *right, "{wrong}");
            assert_eq!(repair(right, ""), *right, "the fix is left alone");
        }
    }

    #[test]
    fn a_substitution_in_single_quotes_runs() {
        fixed(&[
            ("zip -r logs.zip /var/log -x '*$(date +%Y-%m-%d)*'", "zip -r logs.zip /var/log -x \"*$(date +%Y-%m-%d)*\""),
            ("tar czf l.tgz --exclude='*$(date +%F)*' logs", "tar czf l.tgz --exclude=\"*$(date +%F)*\" logs"),
            ("find . -name '*.log' ! -name '*`date +%F`*'", "find . -name '*.log' ! -name \"*`date +%F`*\""),
            ("cp a.txt 'a-$(date +%F).txt'", "cp a.txt \"a-$(date +%F).txt\""),
            ("D='$(date +%F)'; tar czf \"$D.tgz\" .", "D=\"$(date +%F)\"; tar czf \"$D.tgz\" ."),
            ("grep '$(date +%b)' app.log | wc -l", "grep \"$(date +%b)\" app.log | wc -l"),
            ("echo 'done $(date)' >> run.log", "echo \"done $(date)\" >> run.log"),
            // its own quotes cut the text in three
            ("zip -r l.zip . -x '*$(date '+%F')*'", "zip -r l.zip . -x \"*$(date '+%F')*\""),
            // what double quotes would change stays in single ones
            ("sed -i '$s/old\\\\/$(date +%F)/' f", "sed -i '$s/old\\\\/'\"$(date +%F)\"'/' f"),
        ]);
    }

    #[test]
    fn a_variable_or_home_in_quotes_is_expanded() {
        fixed(&[
            ("du -sh '$HOME/logs'", "du -sh \"$HOME/logs\""),
            ("ps -u '$USER'", "ps -u \"$USER\""),
            ("for f in *.txt; do mv '$f' \"old-$f\"; done", "for f in *.txt; do mv \"$f\" \"old-$f\"; done"),
            ("tar czf b.tgz '~/My Files'", "tar czf b.tgz \"$HOME/My Files\""),
            ("LOGS='$HOME/logs'; du -sh \"$LOGS\"", "LOGS=\"$HOME/logs\"; du -sh \"$LOGS\""),
            ("ls -l \"~/logs\"", "ls -l \"$HOME/logs\""),
            ("cd \"~\"", "cd \"$HOME\""),
        ]);
    }

    #[test]
    fn a_glob_that_names_files_is_left_to_the_shell() {
        fixed(&[
            ("rm 'logs/*.log'", "rm logs/*.log"),
            ("mv \"my logs/*.log\" old/", "mv \"my logs/\"*.log old/"),
            ("rm `cat old` 'logs/*.log'", "rm `cat old` logs/*.log"),
            ("wc -l \"$d/*.txt\"", "wc -l \"$d/\"*.txt"),
        ]);
    }

    #[test]
    fn what_is_evaluated_later_or_meant_as_written_is_left_alone() {
        for command in [
            "awk '{print $NF}' f", "awk 'FNR == 2 {print $(NF-1)}' f", "gawk -F: '{print $HOME}' f", "sed -n '2,$p' f",
            "sh -c 'echo $(date)'", "find . -exec sh -c 'mv \"$1\" \"$(basename \"$1\")\"' _ {} \\;", "ls | xargs -I {} bash -c 'echo $(date) {}'",
            "alias now='echo $(date +%s)'", "export PS1='$(whoami)@$HOSTNAME: '", "PROMPT_COMMAND='history -a; echo $(date)'",
            "trap 'rm -f $(cat list)' EXIT", "ssh host 'cd $HOME && ls ~/x'", "watch 'ls $(pwd)'", "su -c 'echo $HOME' bob",
            "echo 'export PATH=\"$HOME/bin:$PATH\"' >> ~/.bashrc", "echo '0 2 * * * tar czf b-$(date +%F).tgz /srv' | crontab -",
            "grep -rn '$HOME' scripts", "grep '\\$(date)' x.sh", "echo '$5 and $(NF)'", "perl -lane 'print $F[2]' f",
            "find . -name '*.log'", "zip -r a.zip . -x '*.log'", "ls -I '*.tmp'", "ls --ignore='*.tmp'", "du -sh --exclude '*.iso'",
            "tr '~' '\\n' < f", "paste -sd'~' f", "git config core.excludesfile '~/.gitignore'", "printf $'a\\tb'", "echo \"it's $(date)\"",
            "ls -d \"${p%/*}\"", "wc -l `find . -name \"*.c\"`", "cat $(find . -name '*.foo')", "CLEAN='find $HOME -name $1'",
            "echo \"$(awk '{print $1}' f)\"", "echo 'unclosed $(date)", "cat <<'EOF'\n'$(date)'\nEOF", "",
        ] {
            assert_eq!(repair(command, ""), command);
        }
        let written = "grep -F '$(date +%F)' run.sh";
        assert_eq!(repair(written, "find where run.sh says $(date +%F)"), written);
        assert_eq!(repair("rm '*'", "delete the file named *"), "rm '*'");
    }
}
