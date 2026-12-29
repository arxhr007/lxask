//! Slips in the small print of text commands that have one right fix: a pattern written
//! for `grep -E` without the `-E`, `uniq -d` where "exactly once" was asked, `comm` on
//! files that are not sorted. The command is well formed and runs, so the validator has
//! nothing to say, and the answer is wrong. Every rule needs the command to show the slip;
//! those about meaning also need the request to say what was meant.

use crate::constraints::Miss;
use crate::py::{group_or_empty, Captures, LazyRe};
use crate::{re, re_fn};

const STAGE: &str = r"(?:^|(?<=[|;&(]))(\s*(?:sudo\s+)?";

// --- grep
static GREP: LazyRe = re_fn!(format!(r#"{STAGE}grep)\b((?:'[^']*'|"[^"]*"|[^|;&)'"])*)"#), "");
static GREP_DIALECT: LazyRe = re!(r"(?:^|\s)(?:-[a-zA-Z]*[EPFG]|--(?:extended|basic|perl)-regexp|--fixed-strings)");
static GREP_ANY_CASE: LazyRe = re!(r"(?:^|\s)(?:-[a-zA-Z]*[iy]|--ignore-case)");
static QUOTED: LazyRe = re!(r#"'([^']*)'|"([^"]*)""#);
// `[0-9]+`, `(a|b)`, `foo|bar`: operators only in an extended pattern
static EXTENDED: LazyRe = re!(r"\][+?]|\]\{\d|\([^()]*\|[^()]*\)|\)[+?]|[\w\]]\|[\w\[^]");
static ESCAPED: LazyRe = re!(r"\\[+?|(){}]");

fn extended_grep(command: &str, task: &str) -> String {
    GREP.sub_with(command, 0, |caps: &Captures| {
        let (program, args) = (group_or_empty(caps, 1), group_or_empty(caps, 2));
        let pattern = QUOTED.search(args).map(|q| format!("{}{}", group_or_empty(&q, 1), group_or_empty(&q, 2))).unwrap_or_default();
        // a request that writes the pattern itself may well mean the character
        if GREP_DIALECT.is_match(args) || !EXTENDED.is_match(&pattern) || ESCAPED.is_match(&pattern) || pattern.contains(['`', '$']) || task.contains(&pattern) {
            return group_or_empty(caps, 0).to_string();
        }
        format!("{program} -E{args}")
    })
}

static ANY_CASE: LazyRe = re!(
    concat!(
        r"\bcase[\s-]*insensitiv\w*|\bignor\w*\s+(?:the\s+|letter\s+|upper\s*/?\s*lower\s+)*case\b|\b(?:regardless|irrespective)\s+of\s+(?:the\s+|its\s+|letter\s+)*case\b|",
        r"\bany\s+(?:letter\s+)?(?:case|capitali[sz]ation)\b|\b(?:upper|lower)(?:\s*case)?\s+or\s+(?:upper|lower)\s*case\b"
    ),
    "i"
);
static FOLDS_CASE: LazyRe = re!(r"\btr\b|\bto(?:lower|upper)\b|\bIGNORECASE\b|\buniq\b[^|]*\s-[a-zA-Z]*i|\bsort\b[^|]*\s-[a-zA-Z]*f");
static FIND_NAME: LazyRe = re!(r"(?<=\s)-name(?=\s)");

fn any_case(command: &str, task: &str) -> String {
    if !ANY_CASE.is_match(task) || FOLDS_CASE.is_match(command) || GREP_ANY_CASE.is_match(command) || command.contains("-iname") || command.contains("-iregex") {
        return command.to_string();
    }
    if GREP.finditer(command).len() == 1 {
        return GREP.sub_with(command, 0, |caps: &Captures| format!("{} -i{}", group_or_empty(caps, 1), group_or_empty(caps, 2)));
    }
    if FIND_NAME.is_match(command) { FIND_NAME.sub(command, "-iname") } else { command.to_string() }
}

// --- uniq
static UNIQ: LazyRe = re_fn!(format!(r"{STAGE}uniq)\s+(-[du]|--repeated|--unique)(?=\s*(?:$|[|;&)>]))"), "");
static ONCE: LazyRe = re!(
    r"\b(?:appear\w*|occur\w*|present|show\w*\s+up)\s+(?:exactly\s+|only\s+|just\s+)once\b|\bnot\s+repeated\b|\bnever\s+repeat\w*\b",
    "i"
);
static MORE_THAN_ONCE: LazyRe = re!(
    r"\bmore\s+than\s+(?:once|one\s+time)\b|\bat\s+least\s+(?:twice|(?:two|2)\s+times)\b|\btwice\s+or\s+more\b|\bmultiple\s+times\b",
    "i"
);

fn uniq(command: &str, task: &str) -> String {
    let wanted = match (ONCE.is_match(task), MORE_THAN_ONCE.is_match(task)) {
        (true, false) => "-u",
        (false, true) => "-d",
        _ => return command.to_string(),
    };
    UNIQ.sub_with(command, 0, |caps: &Captures| {
        let flag = if matches!(group_or_empty(caps, 2), "-u" | "--unique") { "-u" } else { "-d" };
        if flag == wanted { group_or_empty(caps, 0).to_string() } else { format!("{} {wanted}", group_or_empty(caps, 1)) }
    })
}

// --- comm: files that are not sorted make it miss lines, with an error after the fact
static COMM: LazyRe = re_fn!(format!(r#"{STAGE}comm(?:\s+-[123]+|\s+-i)*)\s+([\w./~$-]+|'[^']+'|"[^"]+")\s+([\w./~$-]+|'[^']+'|"[^"]+")(?=\s*(?:$|[|;&)>]))"#), "");
static SORTED: LazyRe = re!(r"\bsort", "i");

fn comm(command: &str, task: &str) -> String {
    if SORTED.is_match(task) || SORTED.is_match(command) {
        return command.to_string();
    }
    COMM.sub_with(command, 0, |caps: &Captures| {
        let (one, two) = (group_or_empty(caps, 2), group_or_empty(caps, 3));
        if one == "-" || two == "-" {
            return group_or_empty(caps, 0).to_string();
        }
        format!("{} <(sort {one}) <(sort {two})", group_or_empty(caps, 1))
    })
}

// --- cut: "the first 5 characters" is 1-5, not the fifth
static FIRST_CHARACTERS: LazyRe = re!(r"\bfirst\s+(\d+)\s+(?:characters?|chars?|letters?|bytes?)\b", "i");
static CUT_ONE: LazyRe = re!(r"(\bcut\s+(?:-[cb]\s*|--(?:characters|bytes)[=\s]\s*))(\d+)(?![\d,-])");

fn first_characters(command: &str, task: &str) -> String {
    let Some(asked) = FIRST_CHARACTERS.search(task).map(|caps| group_or_empty(&caps, 1).to_string()) else { return command.to_string() };
    CUT_ONE.sub_with(command, 0, |caps: &Captures| {
        let at = group_or_empty(caps, 2);
        if at != asked || at == "1" { group_or_empty(caps, 0).to_string() } else { format!("{}1-{at}", group_or_empty(caps, 1)) }
    })
}

// find -printf '%s\t%p' cut at spaces: there is none, so the whole line comes out
static TAB_PRINTF: LazyRe = re!(r#"-printf\s+(['"])((?:(?!\1).)*)\1"#);
static CUT_AT_SPACE: LazyRe = re!(r#"(\|\s*cut\b[^|]*?)\s(?:-d\s*|--delimiter[=\s]\s*)(?:' '|" ")"#);

fn cut_at_tab(command: &str) -> String {
    let format = TAB_PRINTF.search(command).map(|caps| group_or_empty(&caps, 2).to_string()).unwrap_or_default();
    let keeps_lines = command.split('|').skip(1).all(|stage| {
        matches!(crate::py::split_ws(stage).first().copied(), Some("sort" | "head" | "tail" | "cut"))
    });
    if !format.contains("\\t") || format.contains(' ') || !keeps_lines {
        return command.to_string();
    }
    CUT_AT_SPACE.sub_with(command, 0, |caps: &Captures| group_or_empty(caps, 1).to_string())
}

// --- "the file named my notes.txt": rm my notes.txt removes two others
static SPACED_NAME: LazyRe = re!(
    r#"\b(?:file|folder|directory|document)\s+(?:named|called)\s+([\w-]+(?: [\w-]+){1,3}\.\w{1,5})(?=\s*$|[.,;:?!](?:\s|$)|\s+(?:in|to|from|into|under|and|on|at)\b)"#,
    "i"
);

fn spaced_name(command: &str, task: &str) -> String {
    let Some(name) = SPACED_NAME.search(task).map(|caps| group_or_empty(&caps, 1).to_string()) else { return command.to_string() };
    let quoted = |at: usize| command[..at].chars().filter(|c| *c == '\'').count() % 2 == 1 || command[..at].chars().filter(|c| *c == '"').count() % 2 == 1;
    match command.find(&name) {
        Some(at) if !quoted(at) && command[..at].ends_with(' ') && command.matches(&name).count() == 1 => {
            format!("{}'{name}'{}", &command[..at], &command[at + name.len()..])
        }
        _ => command.to_string(),
    }
}

// --- sed
static FIRST_ON_EACH: LazyRe = re!(r"\bonly\s+the\s+first\b[^.]*?\b(?:on|in|of)\s+(?:each|every)\s+line\b", "i");
static SED_GLOBAL: LazyRe = re!(r#"(\bsed\b[^|]*?\bs([/|#,])(?:\\.|(?!\2).)*\2(?:\\.|(?!\2).)*\2)g(?=['"\s;]|$)"#);

fn first_on_each_line(command: &str, task: &str) -> String {
    if !FIRST_ON_EACH.is_match(task) {
        return command.to_string();
    }
    SED_GLOBAL.sub_with(command, 0, |caps: &Captures| group_or_empty(caps, 1).to_string())
}

static IN_PLACE: LazyRe = re!(
    r"\bin[\s-]place\b|\b(?:chang|edit|modify|updat|overwrit)\w*\s+(?:the|that)\s+(?:original\s+)?file(?:\s+itself)?\s*(?:$|[.,;])|\bsave\s+(?:it|the\s+(?:result|change)s?)\s+(?:back\s+)?(?:in|to)\s+the\s+same\s+file\b",
    "i"
);
// "without changing the file", "leave the file as it is": the opposite, and adding -i
// there would destroy what the request asks to keep. Any such word settles it.
static KEEPS_FILE: LazyRe = re!(
    r"\b(?:without|not|never|no|don'?t|doesn'?t|avoid\w*|instead\s+of|rather\s+than|leav\w*|keep\w*|untouched|unchanged|intact|print|show|display|output|preview|see|view|copy|new\s+file)\b",
    "i"
);

pub(crate) fn asks_in_place(task: &str) -> bool {
    IN_PLACE.is_match(task) && !KEEPS_FILE.is_match(task)
}

static PLAIN_SED: LazyRe = re!(r"^\s*(?:sudo\s+)?sed(?=\s)(?![^|]*\s(?:-[a-zA-Z]*[in]|--in-place|--quiet|--silent))[^|;&<>]*$");
static WRITES: LazyRe = re!(r">|\s-i|--in-place|\s-pi|\b(?:tee|sponge|mv|cp|perl|ed|ex|vim?|python3?|patch|truncate|dos2unix|unix2dos|rm|install|dd)\b|\s-o|--output\b|\binplace\b");
static ONLY_PRINTS: LazyRe = re!(r"^\s*(?:sudo\s+)?(?:grep|egrep|awk|sort|uniq|cut|tr|head|tail|cat|tac|sed)\b");

fn in_place(command: &str, task: &str) -> String {
    if asks_in_place(task) && PLAIN_SED.is_match(command) {
        return command.replacen("sed", "sed -i", 1);
    }
    command.to_string()
}

// --- today and yesterday
// not today.log, access-today or 'today': those are names
static DAY: LazyRe = re!(r#"(?<![\w./'"`-])(?:today|yesterday)(?!\.\w|[\w/"`-]|'(?!s\b))"#, "i");
static DAY_WORD: LazyRe = re!(r"(?<![A-Za-z])(today|yesterday)(?:'s)?(?![A-Za-z])");
static DAY_MEANT_AS_TEXT: LazyRe =
    re!(r#"\b(?:words?|text|string|contain\w*|mention\w*|say\w*|named|called)\s+['"`]?(?:today|yesterday)\b(?!'s)"#, "i");
static NEWER_DAY: LazyRe = re!(r#"-newer(?:mt)?\s+['"]?(today|yesterday)['"]?(?=\s|\)|$)"#);
static NAME_PATTERN: LazyRe = re!(r#"((?:\s-i?(?:name|path|wholename)\s+|\s--exclude[=\s]\s*|\s-x\s+))(?:'([^']*)'|"([^"]*)"|([^\s'"|;&()]+))"#);
static GREP_DAY: LazyRe = re!(r#"(\b[ef]?grep\s+(?:-\S+\s+)*)['"]?(today|yesterday)['"]?(?=\s|$)"#);

static ONLY_THE_DATE: LazyRe = re!(r#"((?:\s-i?(?:name|path|wholename)\s+|\s--exclude[=\s]\s*|\s-x\s+)"(?:[\w./-]*/)?)(\$\(date[^()"]*\))""#);

fn date_of(day: &str) -> &'static str {
    if day == "yesterday" { "$(date -d yesterday +%F)" } else { "$(date +%F)" }
}

/// `grep today app.log`, `find -name '*yesterday*'` and `find -newer today` (a file called
/// "today") look for the word where the request means the day. Programs that do know the word
/// (`journalctl --since today`) are not touched.
fn days(command: &str, task: &str) -> String {
    if !DAY.is_match(task) || DAY_MEANT_AS_TEXT.is_match(task) || command.contains("journalctl") {
        return command.to_string();
    }
    let command = NEWER_DAY.sub_with(command, 0, |caps: &Captures| format!("-newermt \"{}\"", date_of(group_or_empty(caps, 1))));
    let command = NAME_PATTERN.sub_with(&command, 0, |caps: &Captures| {
        let pattern = format!("{}{}{}", group_or_empty(caps, 2), group_or_empty(caps, 3), group_or_empty(caps, 4));
        if !pattern.contains('*') || pattern.contains(['$', '`', '\\', '"']) || !DAY_WORD.is_match(&pattern) {
            return group_or_empty(caps, 0).to_string();
        }
        let dated = DAY_WORD.sub_with(&pattern, 0, |day: &Captures| date_of(group_or_empty(day, 1)).to_string());
        format!("{}\"{dated}\"", group_or_empty(caps, 1))
    });
    // --exclude="logs/$(date +%F)" leaves out one file of just that name, not app-2026-01-31.log
    let command = if LEAVES_OUT_A_DAY.is_match(task) {
        ONLY_THE_DATE.sub_with(&command, 0, |caps: &Captures| format!("{}*{}*\"", group_or_empty(caps, 1), group_or_empty(caps, 2)))
    } else {
        command
    };
    GREP_DAY.sub_with(&command, 0, |caps: &Captures| format!("{}\"{}\"", group_or_empty(caps, 1), date_of(group_or_empty(caps, 2))))
}

static LEAVES_OUT_A_DAY: LazyRe = re!(
    concat!(
        r"\b(?:except|but|not|skip\w*|exclud\w*|without|leav\w*|other\s+than|ignor\w*)\s+",
        r"(?:(?:for|not|out|the|any|all|ones?|those|files?|logs?|from|of|that|with|modified|changed|created|dated|which|is|are|was|were|anything)\s+)*",
        r"(today|yesterday)(?:'s)?\b(?!\.\w|[-/])"
    ),
    "i"
);
static LOOKS_AT_DATES: LazyRe =
    re!(r"\bdate\b|\s-(?:[acm](?:time|min)|newer\w*|daystart|tt?)\b|strftime|systime|--(?:since|until|newer\w*|older|after|before)\b|\b\d{4}-\d\d-\d\d\b");
static OF_A_DAY: LazyRe = re!(
    concat!(
        r"\b(?:from|modified|changed|created|edited|written|dated|since)\s+(today|yesterday)\b(?!\.\w|[-/']|\s+\w*(?:meeting|call|class))|",
        r"\b(today|yesterday)'s\s+(?:[\w.]+\s+){0,2}(?:files?|logs?|lines?|entries|errors?|warnings?|messages?|photos?|pictures|backups?|reports?|changes|commits)\b"
    ),
    "i"
);

/// `command` with these slips fixed.
pub fn repair(command: &str, task: &str) -> String {
    if command.contains('\n') {
        return command.to_string();
    }
    let mut command = cut_at_tab(&extended_grep(command, task));
    if !task.is_empty() {
        for fix in [any_case, uniq, comm, first_characters, spaced_name, first_on_each_line, in_place, days] {
            command = fix(&command, task);
        }
    }
    command
}

static LINES_AROUND: LazyRe = re!(r"\b(?:the\s+)?(?:next\s+)?(?:\d+|one|two|three|four|five|ten)\s+lines?\s+(?:right\s+|directly\s+|immediately\s+)?(after|before|around|following)\b", "i");
static CONTEXT: LazyRe = re!(r"\s-[a-zA-Z]*[ABC]|--(?:after|before)?-?context");

/// The slips whose fix is not one: an objection, so that the answer is tried again.
pub fn slips(task: &str, command: &str) -> Vec<Miss> {
    let mut misses = Vec::new();
    if asks_in_place(task) && ONLY_PRINTS.is_match(command) && !WRITES.is_match(command) {
        misses.push(Miss::slip("the request changes the file; this command only prints the result"));
    }
    if !LOOKS_AT_DATES.is_match(command) {
        if let Some(caps) = LEAVES_OUT_A_DAY.search(task) {
            let day = group_or_empty(&caps, 1).to_lowercase();
            misses.push(Miss::slip(format!("the request leaves out {day}'s; nothing in the command looks at the date")));
        } else if let (Some(caps), false) = (OF_A_DAY.search(task), DAY_WORD.is_match(command) || DAY_MEANT_AS_TEXT.is_match(task)) {
            let day = format!("{}{}", group_or_empty(&caps, 1), group_or_empty(&caps, 2)).to_lowercase();
            misses.push(Miss::slip(format!("the request says {day}; nothing in the command looks at the date")));
        }
    }
    if LINES_AROUND.is_match(task) && GREP.is_match(command) && !CONTEXT.is_match(command) && !command.contains("awk") && !command.contains("sed") {
        misses.push(Miss::slip("the request asks for the lines around a match; grep prints them with -A, -B or -C"));
    }
    misses
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slips_with_one_fix_are_fixed() {
        for (task, before, after) in [
            ("print every number in mix.txt", "grep -o '[0-9]+' mix.txt", "grep -E -o '[0-9]+' mix.txt"),
            ("lines with error or fail in a.log", "cat a.log | grep 'error|fail'", "cat a.log | grep -E 'error|fail'"),
            ("count the lines of m.txt that mention warning in any letter case", "grep -c warning m.txt", "grep -i -c warning m.txt"),
            ("find readme files, ignoring case", "find . -name 'readme*'", "find . -iname 'readme*'"),
            ("print the lines that appear exactly once in ids.txt", "sort ids.txt | uniq -d", "sort ids.txt | uniq -u"),
            ("search app.log for lines from today", "grep -F 'today' app.log", "grep -F \"$(date +%F)\" app.log"),
            ("delete the logs whose name has yesterday's date", "find . -name '*yesterday*' -delete", "find . -name \"*$(date -d yesterday +%F)*\" -delete"),
            ("zip the logs except today's", "find logs -name '*.log' ! -newer today | zip l.zip -@", "find logs -name '*.log' ! -newermt \"$(date +%F)\" | zip l.zip -@"),
            ("archive logs but not the files from today", "tar czf l.tgz logs --exclude=\"logs/$(date +%F)\"", "tar czf l.tgz logs --exclude=\"logs/*$(date +%F)*\""),
            ("zip logs but skip today's", "zip -r l.zip logs -x '*today*'", "zip -r l.zip logs -x \"*$(date +%F)*\""),
            ("lines that occur more than once", "sort ids.txt | uniq --unique", "sort ids.txt | uniq -d"),
            ("lines in both one.txt and two.txt", "comm -12 one.txt two.txt", "comm -12 <(sort one.txt) <(sort two.txt)"),
            ("print the first 5 characters of each line", "cut -c 5 codes.txt", "cut -c 1-5 codes.txt"),
            ("print the first 5 characters of each line", "cut --characters=5 codes.txt", "cut --characters=1-5 codes.txt"),
            ("the largest file in data", "find data -printf '%s\\t%p\\n' | sort -nr | head -n 1 | cut -d ' ' -f 2-", "find data -printf '%s\\t%p\\n' | sort -nr | head -n 1 | cut -f 2-"),
            ("delete the file named my notes.txt", "rm my notes.txt", "rm 'my notes.txt'"),
            ("replace only the first x on each line of a.txt with y", "sed 's/x/y/g' a.txt", "sed 's/x/y/' a.txt"),
            ("replace a with b in c.txt, in place", "sed 's/a/b/g' c.txt", "sed -i 's/a/b/g' c.txt"),
        ] {
            assert_eq!(repair(before, task), after, "{task}");
            assert_eq!(repair(after, task), after, "a fixed command stays: {task}");
        }
    }

    #[test]
    fn commands_that_are_right_are_left_alone() {
        for (task, command) in [
            ("lines containing a|b in f.txt", "grep 'a|b' f.txt"),
            ("numbers in f.txt", r"grep -o '[0-9]\+' f.txt"),
            ("numbers in f.txt", "grep -oP '[0-9]+' f.txt"),
            ("lines with (x) in f.txt", "grep '(x)' f.txt"),
            ("count each line of ids.txt", "sort ids.txt | uniq -c"),
            ("run the job only once", "sort ids.txt | uniq -c"),
            ("lines in both sorted files a and b", "comm -12 a b"),
            ("lines in both a and b", "comm -12 <(sort a) <(sort b)"),
            ("print the fifth character of each line", "cut -c 5 codes.txt"),
            ("delete the file named my notes.txt", "rm 'my notes.txt'"),
            ("delete the file named notes.txt", "rm notes.txt"),
            ("print tasks.txt with pending replaced by done, without changing the file", "sed 's/pending/done/g' tasks.txt"),
            ("replace a with b in c.txt but do not edit the file", "sed 's/a/b/' c.txt"),
            ("Which lines appear at least 2 times? Print each repeated line only once.", "sort f | uniq -d"),
            ("count each word in f, case insensitive", "grep -o . f | tr '[:upper:]' '[:lower:]' | sort | uniq -c"),
            ("users on this tty", "who | grep \"$(tty | sed 's:/dev/::')\""),
            ("replace the first x on line 3", "sed '3s/x/y/' a.txt"),
            ("show c.txt with a replaced by b", "sed 's/a/b/g' c.txt"),
            ("size and name of each file", "find . -printf '%s\\t%p\\n' | awk '{print $1}' | cut -d ' ' -f 1"),
        ] {
            assert_eq!(repair(command, task), command, "{task}");
        }
    }

    #[test]
    fn slips_without_one_fix_are_objected_to() {
        assert_eq!(slips("remove the lines containing debug from f.txt, changing the file", "grep -v debug f.txt").len(), 1);
        assert!(slips("print a file in uppercase without changing the file", "tr a-z A-Z < f.txt").is_empty());
        assert!(slips("sort the lines of f.txt in place", "sort f.txt -of.txt").is_empty());
        assert!(slips("remove the lines containing debug from f.txt, in place", "grep -v debug f.txt > t && mv t f.txt").is_empty());
        assert_eq!(slips("the line with BEGIN and the 2 lines after it", "grep BEGIN s.txt | tail -n 2").len(), 1);
        assert!(slips("the line with BEGIN and the 2 lines after it", "grep -A 2 BEGIN s.txt").is_empty());
    }

    #[test]
    fn a_day_is_left_as_a_word_where_it_is_one() {
        for (task, command) in [
            ("show today's ssh log", "journalctl -u ssh --since today"),
            ("show today's errors", "journalctl --since today | grep today"),
            ("find files called today", "find . -name '*today*'"),
            ("count lines of notes.txt containing 'today'", "grep -c today notes.txt"),
            ("show today.log", "grep -n today today.log"),
            ("find the reports", "find . -name '*today*'"),
            ("print yesterday's date", "date -d yesterday +%F"),
        ] {
            assert_eq!(repair(command, task), command, "{task}");
        }
    }

    #[test]
    fn a_day_left_out_needs_a_date() {
        let missed = |task: &str, command: &str| slips(task, command).iter().any(|miss| miss.detail.contains("looks at the date"));
        assert!(missed("compress every .log file in logs but not today's", "gzip logs/*.log"));
        assert!(missed("zip the logs, skip the ones from yesterday", "zip -r l.zip logs"));
        assert!(missed("sync photos but skip today's files", "rsync -a --exclude='today/' photos/ /mnt/backup/"));
        assert!(missed("tar all logs except yesterday's", "find logs ! -name 'yesterday.log' | cpio --create > logs.tar"));
        assert!(missed("find error lines from yesterday in server.log", "grep error server.log"));
        assert!(missed("list today's files", "ls"));
        for (task, command) in [
            ("compress the logs except today's", "find logs -name '*.log' -mtime +0 -exec gzip {} +"),
            ("tar logs without today's files", "tar czf l.tgz --exclude=\"*$(date +%F)*\" logs"),
            ("without sudo show who logged in today", "last"),
            ("without awk count the lines in today.log", "wc -l today.log"),
            ("show today's date", "cal"),
            ("count the words in the notes from today's meeting", "wc -w meeting-notes.txt"),
            ("copy today's log to backup", "cp today.log backup/"),
            ("show today's ssh errors", "journalctl -u ssh --since today -p err"),
        ] {
            assert!(!missed(task, command), "{task}");
        }
    }
}
