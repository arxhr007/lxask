//! Commands that run and do something close to the request, with one right correction:
//! `grep X *.log | wc -l` where a count for each file was asked, `cut -f 3,1`, which
//! prints 1 and 3, `sort f > f`, which empties f before reading it. As in `details`, the
//! command has to show the slip, and where the meaning decides, the request has to say it.

use crate::details::asks_in_place;
use crate::py::{group_or_empty, split_ws, Captures, LazyRe};
use crate::safety::{overwritten_input, Overwritten};
use crate::{re, re_fn};

/// One shell word: quoted parts and plain characters.
const WORD: &str = r#"(?:'[^']*'|"[^"]*"|\\.|[^\s'"\\|;&<>()`])+"#;
/// The arguments of one simple command, up to a pipe, separator or redirect.
const ARGS: &str = r#"((?:'[^']*'|"[^"]*"|[^|;&<>()'"`])*)"#;

static WORDS: LazyRe = re_fn!(WORD.to_string(), "");

fn words(args: &str) -> Vec<String> {
    WORDS.finditer(args).iter().map(|caps| group_or_empty(caps, 0).to_string()).collect()
}

fn unquoted(word: &str) -> String {
    word.replace(['\'', '"'], "")
}

fn is_glob(word: &str) -> bool {
    !word.starts_with(['\'', '"']) && word.contains(['*', '?'])
}

// --- grep

static GREP: LazyRe = re_fn!(format!(r"(?:^|(?<=[|;&(]))(\s*(?:sudo\s+)?(?:xargs\s[^|;&<>()]*?)?\bgrep)(?=\s){ARGS}"), "");

struct Grep {
    /// The one-letter options, together.
    short: String,
    plain: bool,
    pattern: String,
    files: Vec<String>,
}

impl Grep {
    /// None for options that take a value or that this does not know.
    fn parse(args: &str) -> Option<Grep> {
        let mut grep = Grep { short: String::new(), plain: true, pattern: String::new(), files: Vec::new() };
        let (mut operands, mut ended) = (Vec::new(), false);
        for word in words(args) {
            if ended || !word.starts_with('-') || word == "-" {
                operands.push(word);
            } else if word == "--" {
                ended = true;
            } else if word.starts_with("--") {
                match word.as_str() {
                    "--recursive" => grep.short.push('r'),
                    "--ignore-case" => grep.short.push('i'),
                    "--fixed-strings" => grep.short.push('F'),
                    "--count" => grep.short.push('c'),
                    "--files-with-matches" => grep.short.push('l'),
                    "--line-number" => grep.short.push('n'),
                    "--invert-match" => grep.short.push('v'),
                    _ if word.starts_with("--include=") || word.starts_with("--exclude") || word.starts_with("--color") => {}
                    _ => return None,
                }
                grep.plain = false;
            } else if word[1..].chars().all(|c| "EFGPivwxclLnHhrRsoqaz".contains(c)) {
                grep.short.push_str(&word[1..]);
            } else {
                return None;
            }
        }
        if operands.is_empty() {
            return None;
        }
        grep.pattern = operands.remove(0);
        grep.files = operands;
        Some(grep)
    }

    fn has(&self, any: &str) -> bool {
        self.short.contains(|c| any.contains(c))
    }

    fn many_files(&self) -> bool {
        self.has("rR") || self.files.len() > 1 || self.files.iter().any(|f| is_glob(f))
    }
}

static EACH_FILE: LazyRe = re!(r"\b(?:each|every|per)\b(?:\s+[^\s,?;]*[\w*`'\x22]){0,3}?\s+files?\b|\bper[\s-]file\b|\bboth\s+files\b|\beach\s+of\s+(?:the|these|those)\s+(?:\S+\s+)?files\b", "i");
static HOW_MANY_LINES: LazyRe = re!(r"\bhow\s+many\b|\bcount\w*\b|\bnumber\s+of\b", "i");
static IN_TOTAL: LazyRe = re!(r"\b(?:total\w*|altogether|together|combined|overall|sum|how\s+many\s+(?:\S+\s+)?files)\b", "i");
static HOW_MANY_FILES: LazyRe = re!(
    r"\b(?:how\s+many|number\s+of|count(?:\s+the)?)\s+(?:(?!lines\b)\S+\s+)?files\b(?:[^.?!]|\.\w)*\b(?:contain|mention|includ|have|has|hold|match)\w*",
    "i"
);
static WHICH_FILES: LazyRe = re!(
    concat!(
        r"\b(?:which|what)\s+(?:of\s+the\s+)?(?:\S+\s+)?files\b(?:[^.?!]|\.\w)*\b(?:contain|mention|includ|have|has|hold|match)\w*|",
        r"\b(?:only|just)\s+(?:give\s+me\s+|list\s+|print\s+|show\s+)?the\s+file\s?names?\b"
    ),
    "i"
);
static ABOUT_LINES: LazyRe = re!(r"\blines?\b|\bcounts?\b|\bhow\s+many\b|\bmatche[sd]\b", "i");
static NEGATED: LazyRe = re!(r"\b(?:not|never|without|lack\w*|no|none|\w+n't|(?:do|does|did|is|are|was|were|have|has)nt)\b", "i");
static BELOW: LazyRe = re!(r"\b(?:under|recursiv\w*|sub-?(?:folders?|director\w+)|nested|anywhere\s+in)\b", "i");
static DIRECTORY_GLOB: LazyRe = re!(r"^[\w.~/-]*\w/\*$");
static WC_LINES: LazyRe = re!(r"^\s*\|\s*wc\s+-l\s*$");
static LINE_NUMBERS: LazyRe = re!(r"\bline\s+numbers?\b", "i");
static NUMBERS_ONLY: LazyRe = re!(
    r"\b(?:only|just)\s+(?:print\s+|show\s+|give\s+me\s+|list\s+)?(?:the\s+)?(?:line\s+)?numbers?\b|\bnumbers?\s+(?:only|alone)\b|\bnot\s+the\s+(?:lines?|text)\b",
    "i"
);
static SAYS_OR: LazyRe = re!(r"\bor\b|\beither\b|\bany\s+of\b", "i");
static WORDS_OR: LazyRe = re!(r"^[\w -]+(?:\|[\w -]+)+$");

fn grep_files(command: &str, task: &str) -> String {
    let found = GREP.finditer(command);
    let Some(caps) = found.last() else { return command.to_string() };
    let (program, args) = (group_or_empty(caps, 1), group_or_empty(caps, 2));
    let Some(grep) = Grep::parse(args) else { return command.to_string() };
    let at = caps.get(0).unwrap();
    let (before, after) = (&command[..at.start()], &command[at.end()..]);
    let piped = program.contains("xargs");
    let mut args = args.to_string();
    let mut deeper = "";
    // docs/* names the directories in docs, which grep without -r only complains about
    if let [dir] = &grep.files[..] {
        if !grep.has("rR") && DIRECTORY_GLOB.is_match(dir) && BELOW.is_match(task) {
            let at = args.rfind(dir.as_str()).unwrap();
            args = format!("{}{}{}", &args[..at], &dir[..dir.len() - 2], &args[at + dir.len()..]);
            deeper = " -r";
        }
    }
    let counted = WC_LINES.is_match(after);
    if (piped || grep.many_files()) && !grep.has("lLcoqh") {
        if counted && HOW_MANY_FILES.is_match(task) && !NEGATED.is_match(task) {
            return format!("{before}{program}{deeper} -l{args}{after}");
        }
        if counted && EACH_FILE.is_match(task) && HOW_MANY_LINES.is_match(task) && !IN_TOTAL.is_match(task) {
            return format!("{before}{program}{deeper} -c{}", crate::py::rstrip(&args));
        }
        if after.trim().is_empty() && WHICH_FILES.is_match(task) && !ABOUT_LINES.is_match(task) && !NEGATED.is_match(task) {
            return format!("{before}{program}{deeper} -l{args}{after}");
        }
    }
    if grep.has("n") && !grep.has("rRHlLco") && !piped && before.trim().is_empty() && after.trim().is_empty() {
        if let [file] = &grep.files[..] {
            if !is_glob(file) && LINE_NUMBERS.is_match(task) && NUMBERS_ONLY.is_match(task) {
                return format!("{} | cut -d: -f1", crate::py::rstrip(command));
            }
        }
    }
    format!("{before}{program}{deeper}{args}{after}")
}

/// `grep -F 'warning|error'` looks for that text with the bar in it.
fn grep_either(command: &str, task: &str) -> String {
    if !SAYS_OR.is_match(task) {
        return command.to_string();
    }
    let command = GREP.sub_with(command, 0, |caps: &Captures| {
        let (program, args) = (group_or_empty(caps, 1), group_or_empty(caps, 2));
        let whole = group_or_empty(caps, 0).to_string();
        let Some(grep) = Grep::parse(args) else { return whole };
        let pattern = unquoted(&grep.pattern);
        if !grep.plain || !grep.has("F") || grep.has("EP") || !WORDS_OR.is_match(&pattern) || task.contains(&pattern) {
            return whole;
        }
        let at = args.find(grep.pattern.as_str()).unwrap();
        format!("{program}{}{}", args[..at].replacen('F', "E", 1), &args[at..])
    });
    // "timeout or refused" as `grep timeout | grep refused`, which wants both on one line
    let found = GREP.finditer(&command);
    if let [one, two] = &found[..] {
        let between = &command[one.get(0).unwrap().end()..two.get(0).unwrap().start()];
        if let (true, Some(a), Some(b)) = (between == "|", Grep::parse(group_or_empty(one, 2)), Grep::parse(group_or_empty(two, 2))) {
            let same = |c: char| a.has(&c.to_string());
            if a.plain && b.plain && !a.has("vocl") && !a.files.is_empty() && b.files.is_empty()
                && b.short.chars().all(|c| same(c) || c == 'c') && either_of(task, &unquoted(&a.pattern), &unquoted(&b.pattern))
            {
                let mut short = a.short.clone();
                if b.has("c") {
                    short.push('c');
                }
                let flags = if short.is_empty() { String::new() } else { format!(" -{short}") };
                return format!(
                    "{}{}{flags} -e {} -e {} {}{}",
                    &command[..one.get(0).unwrap().start()], group_or_empty(one, 1), a.pattern, b.pattern,
                    a.files.join(" "), pad(&command[two.get(0).unwrap().end()..])
                );
            }
        }
    }
    command
}

fn pad(rest: &str) -> String {
    let rest = rest.trim();
    if rest.is_empty() { String::new() } else { format!(" {rest}") }
}

/// Whether the request says "ONE or TWO", quotes and a word or two aside.
fn either_of(task: &str, one: &str, two: &str) -> bool {
    let task = task.to_lowercase();
    let (one, two) = (one.to_lowercase(), two.to_lowercase());
    let in_order = |a: &str, b: &str| {
        task.find(a).is_some_and(|at| {
            let rest = &task[at + a.len()..];
            rest.find(b).is_some_and(|to| split_ws(&rest[..to]).contains(&"or") && to < 24)
        })
    };
    in_order(&one, &two) || in_order(&two, &one)
}

// --- lines of one file that are not in another

static NOT_IN: LazyRe = re!(
    concat!(
        r"\b(?:in|from|of)\s+[`'\x22]?([\w./-]+\.\w+)[`'\x22]?,?\s(?:(?!\bboth\b)(?:[^.?!]|\.\w))*?\b(?:not|missing|absent|\w+n't|(?:do|does|did|is|are|was|were|have|has)nt)\b",
        r"(?:(?!\bboth\b)(?:[^.?!]|\.\w))*?\b(?:in|from|on)\s+[`'\x22]?([\w./-]+\.\w+)"
    ),
    "i"
);
static SORT_BOTH: LazyRe = re_fn!(format!(r"^\s*sort\s+({WORD})\s+({WORD})\s*\|\s*uniq\s+-[du]\s*$"), "");
static ONE_GREP: LazyRe = re_fn!(format!(r"^\s*grep(?=\s){ARGS}$"), "");

fn only_in_one(command: &str, task: &str) -> String {
    let Some(asked) = NOT_IN.search(task) else { return command.to_string() };
    let (has, lacks) = (group_or_empty(&asked, 1), group_or_empty(&asked, 2).trim_end_matches('.'));
    if has == lacks {
        return command.to_string();
    }
    if let Some(caps) = SORT_BOTH.search(command) {
        let files = [group_or_empty(&caps, 1), group_or_empty(&caps, 2)];
        if files == [has, lacks] || files == [lacks, has] {
            return format!("comm -23 <(sort {has}) <(sort {lacks})");
        }
    }
    // `grep -Fv old.txt new.txt` looks for the text "old.txt" in new.txt
    if let Some(grep) = ONE_GREP.search(command).and_then(|caps| Grep::parse(group_or_empty(&caps, 1))) {
        if grep.plain && grep.has("v") && grep.short.chars().all(|c| "Fvxi".contains(c)) && unquoted(&grep.pattern) == lacks && grep.files == [has] {
            return format!("grep -Fvx{}f {lacks} {has}", if grep.has("i") { "i" } else { "" });
        }
    }
    command.to_string()
}

static IN_ONE_ONLY: LazyRe = re!(r"\b(?:exactly|only|just)\s+one\s+of\b|\bbut\s+not\s+(?:in\s+)?both\b|\bnot\s+(?:in\s+|shared\s+by\s+)both\b", "i");
static COMM_TWO: LazyRe = re_fn!(format!(r"^\s*comm\s+-(?:23|13|32|31)\s+(<\([^()]*\)|{WORD})\s+(<\([^()]*\)|{WORD})\s*$"), "");

fn in_either_not_both(command: &str, task: &str) -> String {
    if !IN_ONE_ONLY.is_match(task) {
        return command.to_string();
    }
    COMM_TWO.sub_with(command, 0, |caps: &Captures| {
        format!("comm -3 {} {} | tr -d '\\t'", group_or_empty(caps, 1), group_or_empty(caps, 2))
    })
}

// --- "answer same or different"

static VERDICT: LazyRe = re!(
    concat!(
        r"\b(?:answer|print|say|output|reply|respond|echo|just)\b[^.?!]{0,30}?[`'\x22]?\b(same|identical|equal|yes|match)[`'\x22]?,?\s+or\s+",
        r"[`'\x22]?(different|differ|differs|unequal|no|mismatch)\b"
    ),
    "i"
);
static OF_EQUALITY: LazyRe = re!(r"\b(?:same|identical|equal|match\w*)\b", "i");
static NOT_AS_THEY_ARE: LazyRe = re!(r"\border\s+(?:is\s+)?(?:ignored|aside)|\b(?:ignor\w*|regardless|any\s+order|disregard\w*|blank|whitespace|case|differ\s*\?|sorted|unordered)\b", "i");
static INCLUDING_ORDER: LazyRe = re!(r"\bsame\s+order\b|\bincluding\s+(?:line\s+)?order\b", "i");
static COMPARES: LazyRe = re_fn!(
    format!(r"^\s*(?:diff|cmp)(?:\s+(?:-[qs]+|--brief))*\s+(?!-)({WORD})\s+(?!-)({WORD})\s*(?:(?:&?>\s*/dev/null\s*(?:2>&1\s*)?)?&&\s*echo\s+{WORD}\s*\|\|\s*echo\s+{WORD}\s*)?$"),
    ""
);

fn verdict(command: &str, task: &str) -> String {
    let Some(asked) = VERDICT.search(task) else { return command.to_string() };
    let (alike, unlike) = (group_or_empty(&asked, 1), group_or_empty(&asked, 2));
    let rest = task.replacen(group_or_empty(&asked, 0), "", 1);
    if (alike.eq_ignore_ascii_case("yes") && !OF_EQUALITY.is_match(&rest)) || (NOT_AS_THEY_ARE.is_match(&rest) && !INCLUDING_ORDER.is_match(&rest)) {
        return command.to_string();
    }
    COMPARES.sub_with(command, 0, |caps: &Captures| {
        format!("cmp -s {} {} && echo {alike} || echo {unlike}", group_or_empty(caps, 1), group_or_empty(caps, 2))
    })
}

// --- paste puts lines side by side, cat puts files one after the other

static TWO_INTO_ONE: LazyRe = re_fn!(format!(r"^\s*(paste|cat)\s+(?!-)({WORD})\s+(?!-)({WORD})\s*(>\s*{WORD})\s*$"), "");
static ONE_AFTER_OTHER: LazyRe = re!(r"\b(?:join|combin\w*|merg\w*|concatenat\w*|put)\b(?:[^.?!]|\.\w)*\b(?:in)?to\b|\bone\s+after\s+(?:the\s+other|another)\b", "i");
static SIDE_BY_SIDE: LazyRe = re!(
    r"\b(?:side|columns?|fields?|tabs?|tab-\w+|commas?|next\s+to|beside|pair\w*|alternat\w*|interleav\w*|match\w*|line\s+by\s+line|each\s+line|lines|rows?|csv|tsv|paste)\b",
    "i"
);
static NAMED_FIRST: LazyRe = re!(r"[`'\x22]?([\w./-]*\w)[`'\x22]?\s+(?:(?:coming|going|goes|comes)\s+)?first\b(?!\s+\w+\s+of)", "i");
static PASTE_TWO: LazyRe = re_fn!(format!(r"^\s*paste\s+(?!-)({WORD})\s+(?!-)({WORD})(?=\s*(?:$|[|>]))"), "");
static IN_TURN: LazyRe = re!(r"\binterleav\w*|\balternat(?:e|ing|ely)\b|\bone\s+(?:line\s+)?from\s+each\b|\btaking\s+turns\b", "i");

fn joined(command: &str, task: &str) -> String {
    if IN_TURN.is_match(task) {
        return PASTE_TWO.sub_with(command, 0, |caps: &Captures| format!("paste -d '\\n' {} {}", group_or_empty(caps, 1), group_or_empty(caps, 2)));
    }
    if !ONE_AFTER_OTHER.is_match(task) || SIDE_BY_SIDE.is_match(task) {
        return command.to_string();
    }
    TWO_INTO_ONE.sub_with(command, 0, |caps: &Captures| {
        let (mut one, mut two) = (group_or_empty(caps, 2), group_or_empty(caps, 3));
        if NAMED_FIRST.search(task).is_some_and(|first| group_or_empty(&first, 1) == two) {
            (one, two) = (two, one);
        }
        format!("cat {one} {two} {}", group_or_empty(caps, 4))
    })
}

// --- cut prints fields in the order of the file, whatever order they are listed in

static CUT: LazyRe = re_fn!(format!(r"(?:^|(?<=[|;&(]))(\s*)cut(?=\s){ARGS}"), "");
static CUT_BACKSLASH_T: LazyRe = re!(r#"(\bcut\b[^|;&]*?\s(?:-d\s*|--delimiter[=\s]\s*))(?:'\\t'|"\\t")"#);

fn cut_order(command: &str) -> String {
    CUT.sub_with(command, 0, |caps: &Captures| {
        let whole = group_or_empty(caps, 0).to_string();
        let (mut delimiter, mut fields, mut files) = ("\\t".to_string(), String::new(), Vec::new());
        let mut args = words(group_or_empty(caps, 2)).into_iter();
        while let Some(word) = args.next() {
            let mut value = |short: &str, long: &str| {
                if word == short || word == long { args.next() } else { word.strip_prefix(&format!("{long}=")).or(word.strip_prefix(short)).map(String::from) }
            };
            if let Some(given) = value("-d", "--delimiter") {
                delimiter = if given == "$'\\t'" { "\\t".to_string() } else { unquoted(&given) };
            } else if let Some(given) = value("-f", "--fields") {
                fields = unquoted(&given);
            } else if word.starts_with('-') && word != "-" {
                return whole;
            } else {
                files.push(word);
            }
        }
        let numbers: Option<Vec<u32>> = fields.split(',').map(|n| n.parse().ok()).collect();
        let Some(numbers) = numbers.filter(|n| n.windows(2).any(|pair| pair[0] > pair[1])) else { return whole };
        if delimiter != "\\t" && (delimiter.chars().count() != 1 || delimiter == "\\") {
            return whole;
        }
        let columns: Vec<String> = numbers.iter().map(|n| format!("${n}")).collect();
        let split = if delimiter == " " { "[ ]" } else { &delimiter };
        let tail = if group_or_empty(caps, 2).ends_with(' ') { " " } else { "" };
        format!("{}awk -F '{split}' -v OFS='{delimiter}' '{{print {}}}'{}{tail}", group_or_empty(caps, 1), columns.join(", "), pad(&files.join(" ")))
    })
}

// --- sed

static SHOWS_RESULT: LazyRe = re!(
    r"\b(?:show|print|display|output)\s+(?:me\s+)?(?:the\s+)?(?:result\w*|output|(?:changed|edited|new|modified)\s+(?:text|version|contents?|lines))\b|\bwithout\s+(?:chang|modify|edit|touch|alter)\w*\s+(?:the\s+|that\s+)?(?:original\s+)?(?:file|it)\b",
    "i"
);
static SAVES: LazyRe = re!(r"\b(?:sav\w*|in[\s-]place|overwrit\w*|itself|updat\w*|writ\w*|back\s+(?:to|in)|permanent\w*|(?<!without )(?:modify|edit|chang\w*)\s+(?:the\s+)?file)\b", "i");
static SED_IN_PLACE: LazyRe = re_fn!(format!(r"^(\s*(?:sudo\s+)?sed(?:\s+-[nEr]+)*)\s+(?:-i|--in-place)(?=\s){ARGS}(?:&&\s*cat\s+({WORD})\s*)?$"), "");

fn only_shown(command: &str, task: &str) -> String {
    if !SHOWS_RESULT.is_match(task) || SAVES.is_match(&task.replace("without changing the file", "")) {
        return command.to_string();
    }
    SED_IN_PLACE.sub_with(command, 0, |caps: &Captures| {
        let (args, shown) = (crate::py::rstrip(group_or_empty(caps, 2)), group_or_empty(caps, 3));
        if !shown.is_empty() && words(args).last().map(String::as_str) != Some(shown) {
            return group_or_empty(caps, 0).to_string();
        }
        format!("{}{args}", group_or_empty(caps, 1))
    })
}

static ALL_OF_THEM: LazyRe = re!(
    concat!(
        r"\b(?:every|all|each)\b(?:[^.?!]|\.\w)*\b(?:occurrences?|instances?)\b|",
        r"\b(?:turn|convert|change|replace|swap|translate|remove|delete|strip)\s+(?:(?:all|every|each)\s+(?:of\s+)?(?:the\s+)?(?!lines?\b)|(?:the\s+)?(?:tabs|spaces|commas|semicolons|colons|dashes|hyphens|underscores|dots|periods|slashes|quotes|digits|vowels)\b)"
    ),
    "i"
);
static SOME_OF_THEM: LazyRe = re!(r"\b(?:first|last|once|second|third|leading|trailing|beginning|starts?|ends?|only|extra|repeated|consecutive)\b", "i");
static SED_ONCE: LazyRe = re!(r#"(\bsed\b[^|;&]*?['"]s([/|#,])((?:\\.|(?!\2)[^\\])+)\2(?:\\.|(?!\2)[^\\])*\2)(?=['"])"#);

fn every_match(command: &str, task: &str) -> String {
    if !ALL_OF_THEM.is_match(task) || SOME_OF_THEM.is_match(task) {
        return command.to_string();
    }
    SED_ONCE.sub_with(command, 0, |caps: &Captures| {
        let pattern = group_or_empty(caps, 3);
        let anchored = pattern.starts_with('^') || pattern.ends_with('$') || pattern.contains(".*");
        format!("{}{}", group_or_empty(caps, 1), if anchored { "" } else { "g" })
    })
}

static SED_PRINT: LazyRe = re_fn!(format!(r#"^(\s*(?:sudo\s+)?sed)(\s+-n\s+(?:'[^']*'|"[^"]*"))((?:\s+{WORD})+)\s*$"#), "");
static FIRST_CHARACTER: LazyRe = re!(r"\bfirst\s+(?:character|char|letter)\s+(?:of|in|on)\s+(?:each|every)\s+line\b", "i");

fn sed_files(command: &str, task: &str) -> String {
    if FIRST_CHARACTER.is_match(task) {
        for case in ["U", "L"] {
            let whole = format!(r"s/.*/\{case}&/");
            if command.contains(&whole) {
                return command.replacen(&whole, &format!(r"s/./\{case}&/"), 1);
            }
        }
    }
    if !EACH_FILE.is_match(task) {
        return command.to_string();
    }
    // without -s the files are one stream: '2p' is the second line of the first
    SED_PRINT.sub_with(command, 0, |caps: &Captures| {
        let files = words(group_or_empty(caps, 3));
        let several = (files.len() > 1 || files.iter().any(|f| is_glob(f))) && !files.iter().any(|f| f.starts_with('-'));
        format!("{}{}{}{}", group_or_empty(caps, 1), if several { " -s" } else { "" }, group_or_empty(caps, 2), group_or_empty(caps, 3))
    })
}

// --- find, ls, wc

static DIRECTORY_AND_FILE: LazyRe = re_fn!(format!(r"(\s)-type\s+d\s+(?:!|-not)\s+-name\s+({WORD})(?=(?:\s+(?!-o\b|-prune\b|-or\b){WORD})*?\s+-type\s+f\b)"), "");

fn find_types(command: &str) -> String {
    if command.contains("-prune") || command.contains(" -o ") {
        return command.to_string();
    }
    DIRECTORY_AND_FILE.sub_with(command, 0, |caps: &Captures| {
        format!("{}! -path '*/{}/*'", group_or_empty(caps, 1), unquoted(group_or_empty(caps, 2)))
    })
}

// the first line of `ls -l` is "total 12"
static LS_FIRST: LazyRe = re!(
    r"\bls\s+-([a-zA-Z]*l[a-zA-Z]*)((?:\s+[\w./~*-]+)?)\s*\|\s*head\s+(?:-n\s*1|-1)\s*\|\s*awk\s+'\{\s*print\s+\$(?:9|NF)\s*;?\s*\}'"
);
static LS_ORDER: LazyRe = re!("[tSXU]");
// wc prints a total of its own after several files, and the sum counts it again
static WC_SUM: LazyRe = re_fn!(
    format!(r"^\s*wc\s+-l((?:\s+(?!-){WORD})+)\s*\|\s*awk\s+'\{{\s*(\w+)\s*\+=\s*\$1\s*;?\s*\}}\s*END\s*\{{\s*print\s+\2\s*;?\s*\}}'\s*$"),
    ""
);

fn totals(command: &str) -> String {
    let command = LS_FIRST.sub_with(command, 0, |caps: &Captures| {
        let flags: String = group_or_empty(caps, 1).chars().filter(|c| !"lh".contains(*c)).collect();
        if !LS_ORDER.is_match(&flags) {
            return group_or_empty(caps, 0).to_string();
        }
        format!("ls -{flags}{} | head -n 1", group_or_empty(caps, 2))
    });
    WC_SUM.sub_with(&command, 0, |caps: &Captures| {
        let files = words(group_or_empty(caps, 1));
        if files.len() < 2 && !files.iter().any(|f| is_glob(f)) {
            return group_or_empty(caps, 0).to_string();
        }
        format!("cat {} | wc -l", files.join(" "))
    })
}

// --- written over the file it reads

/// `sort f > f`: the shell empties f before sort opens it.
fn over_input(command: &str) -> String {
    match overwritten_input(command) {
        Some(Overwritten { redirect, file, whole: true }) => {
            format!("{} > {file}.tmp && mv {file}.tmp {file}", crate::py::rstrip(&command[..redirect]))
        }
        _ => command.to_string(),
    }
}

static FILTER: LazyRe = re_fn!(format!(r"^\s*(?:sort|uniq|tac|grep\s+(?:-[a-zA-Z]+\s+)*-[a-zA-Z]*v[a-zA-Z]*)\s{ARGS}$"), "");

/// "remove the lines with debug from f.txt, in place" as `grep -v debug f.txt`.
fn saved_in_place(command: &str, task: &str) -> String {
    if !asks_in_place(task) || !FILTER.is_match(command) || command.contains(" -o") {
        return command.to_string();
    }
    match words(command).last() {
        Some(file) if !file.starts_with('-') && !is_glob(file) && file.contains('.') && task.contains(&unquoted(file)) => {
            format!("{} > {file}.tmp && mv {file}.tmp {file}", crate::py::strip(command))
        }
        _ => command.to_string(),
    }
}

/// `command` with these slips corrected.
pub fn repair(command: &str, task: &str) -> String {
    if command.contains('\n') || command.contains("<<") {
        return command.to_string();
    }
    let command = CUT_BACKSLASH_T.sub_with(command, 0, |caps: &Captures| format!("{}$'\\t'", group_or_empty(caps, 1)));
    let mut command = over_input(&totals(&find_types(&cut_order(&command))));
    for fix in [grep_either, grep_files, only_in_one, in_either_not_both, verdict, joined, only_shown, every_match, sed_files, saved_in_place] {
        command = fix(&command, task);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_commands_are_corrected() {
        let mut wrong = Vec::new();
        for (task, before, after) in [
            ("How many lines in each .log file mention failed?", "grep -F 'failed' *.log | wc -l", "grep -c -F 'failed' *.log"),
            ("Count the matching lines in each file under reports for ERROR", "grep -F -- 'ERROR' reports/* | wc -l", "grep -r -c -F -- 'ERROR' reports"),
            ("Count how many files under reports contain OVERDUE", "find reports -type f -print0 | xargs -0 grep -F -- OVERDUE | wc -l", "find reports -type f -print0 | xargs -0 grep -l -F -- OVERDUE | wc -l"),
            ("Which files under docs contain the word needle?", "grep -l -- needle docs/*", "grep -r -l -- needle docs"),
            ("Search src and tell me which files contain a+b", "grep -r -- a+b src", "grep -l -r -- a+b src"),
            ("show the line numbers of the lines containing TODO in c.txt, only the numbers", "grep -n -- TODO c.txt", "grep -n -- TODO c.txt | cut -d: -f1"),
            ("lines in m.txt that contain either warning or error, ignoring case", "grep -iF 'warning|error' m.txt", "grep -iE 'warning|error' m.txt"),
            ("How many lines in s.log mention either `timeout` or `refused`?", "grep -F -- timeout s.log | grep -F -- refused | wc -l", "grep -F -e timeout -e refused s.log | wc -l"),
            ("What lines occur in new.txt but not in old.txt?", "grep -Fv -- old.txt new.txt", "grep -Fvxf old.txt new.txt"),
            ("List the words in `a.txt` that aren't listed in `b.txt`.", "sort a.txt b.txt | uniq -d", "comm -23 <(sort a.txt) <(sort b.txt)"),
            ("lines that occur in exactly one of a.txt and b.txt", "comm -23 <(sort a.txt) <(sort b.txt)", "comm -3 <(sort a.txt) <(sort b.txt) | tr -d '\\t'"),
            ("Do a.txt and b.txt hold the same lines in the same order? Answer `same` or `different`.", "diff -q a.txt b.txt", "cmp -s a.txt b.txt && echo same || echo different"),
            ("Do a.txt and b.txt contain exactly the same lines? Print `yes` or `no`.", "diff -q a.txt b.txt && echo yes || echo no", "cmp -s a.txt b.txt && echo yes || echo no"),
            ("join one.txt and two.txt into all.txt, two.txt first", "paste one.txt two.txt > all.txt", "cat two.txt one.txt > all.txt"),
            ("join a.txt and b.txt into a new file all.txt, with a.txt first", "paste a.txt b.txt > all.txt", "cat a.txt b.txt > all.txt"),
            ("Interleave the lines from l.txt and r.txt", "paste l.txt r.txt", "paste -d '\\n' l.txt r.txt"),
            ("print columns 3 and 1, in that order, of p.tsv", "cut -f 3,1 p.tsv", "awk -F '\\t' -v OFS='\\t' '{print $3, $1}' p.tsv"),
            ("print columns 2 and 1 of p.csv", "sort p.csv | cut -d, -f2,1 | head", "sort p.csv | awk -F ',' -v OFS=',' '{print $2, $1}' | head"),
            ("fourth column of m.tsv", "cut -d '\\t' -f 4 m.tsv", "cut -d $'\\t' -f 4 m.tsv"),
            ("In w.txt, replace every whole-word cat with dog and show me the result.", "sed -i 's/\\bcat\\b/dog/g' w.txt", "sed 's/\\bcat\\b/dog/g' w.txt"),
            ("change colour to color in n.txt and show me the result", "sed -i 's/colour/color/g' n.txt && cat n.txt", "sed 's/colour/color/g' n.txt"),
            ("Turn tabs into commas in f.txt", "sed 's/\\t/,/' f.txt", "sed 's/\\t/,/g' f.txt"),
            ("Print the second line of each file, n.txt and s.txt.", "sed -n '2p' n.txt s.txt", "sed -s -n '2p' n.txt s.txt"),
            ("Make the first character of each line in l.txt uppercase", r"sed 's/.*/\U&/' l.txt", r"sed 's/./\U&/' l.txt"),
            ("py files under src, skipping vendor", "find src -type d ! -name vendor -type f -name '*.py'", "find src ! -path '*/vendor/*' -type f -name '*.py'"),
            ("the most recently modified file in data", "ls -lt data | head -n 1 | awk '{print $9}'", "ls -t data | head -n 1"),
            ("count the lines of all .c files together", "wc -l src/*.c | awk '{total += $1} END {print total}'", "cat src/*.c | wc -l"),
            ("turn shout.txt into uppercase and save it back", "tr a-z A-Z < shout.txt > shout.txt", "tr a-z A-Z < shout.txt > shout.txt.tmp && mv shout.txt.tmp shout.txt"),
            ("remove the lines containing debug from f.txt, changing the file", "grep -v -- debug f.txt", "grep -v -- debug f.txt > f.txt.tmp && mv f.txt.tmp f.txt"),
        ] {
            // the second: a corrected command stays as it is
            for command in [before, after] {
                let got = repair(command, task);
                if got != after {
                    wrong.push(format!("{task}\n  {command}\n  gave {got}\n  not  {after}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn commands_that_are_right_are_left_alone() {
        let mut wrong = Vec::new();
        for (task, command) in [
            ("How many lines in total mention failed in the .log files?", "cat *.log | grep -c failed"),
            ("How many lines across all the log files mention failed?", "grep -h failed *.log | wc -l"),
            ("count the lines with failed in every .log file, all together", "grep failed *.log | wc -l"),
            ("How many lines of a.log mention failed?", "grep failed a.log | wc -l"),
            ("Which files do not contain TODO?", "grep -L TODO *.txt"),
            ("Which files contain TODO, with the matching lines?", "grep TODO *.txt"),
            ("show the line numbers of lines with TODO in c.txt", "grep -n TODO c.txt"),
            ("lines with the text a|b or c in f.txt", "grep -F 'a|b' f.txt"),
            ("lines of a.log with error and with disk", "grep error a.log | grep disk"),
            ("lines in a.txt but not in b.txt", "comm -23 <(sort a.txt) <(sort b.txt)"),
            ("lines of n.txt that do not contain old.txt", "grep -Fv old.txt n.txt"),
            ("what differs between a.txt and b.txt", "diff a.txt b.txt"),
            ("Ignoring line order, are a.txt and b.txt the same? Print same or different.", "diff a.txt b.txt"),
            ("put a.txt and b.txt side by side into c.txt", "paste a.txt b.txt > c.txt"),
            ("print columns 1 and 3", "cut -d, -f 1,3 p.csv"),
            ("print columns 2 to 4", "cut -f 2-4 p.tsv"),
            ("replace a with b in c.txt and save the file", "sed -i 's/a/b/g' c.txt"),
            ("replace a with b in c.txt", "sed -i 's/a/b/g' c.txt"),
            ("replace the first comma on every line with a tab", "sed 's/,/\\t/' f.txt"),
            ("print lines 2 to 4 of a.txt", "sed -n '2,4p' a.txt"),
            ("files or directories", "find . -type d ! -name x"),
            ("total lines", "wc -l a.txt | awk '{n += $1} END {print n}'"),
            ("sort a.txt into b.txt", "sort a.txt > b.txt"),
            ("append a.txt to itself", "cat a.txt >> b.txt"),
            ("write the word notes into notes", "echo notes > notes"),
        ] {
            let got = repair(command, task);
            if got != command {
                wrong.push(format!("{task}\n  {command}\n  gave {got}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
