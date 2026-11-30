//! Build secask.sqlite: the offline documentation index for the cybersecurity catalogue.
//! The tables mirror the lxask docs index (docs/pages FTS5, embeddings, the validation
//! catalogue), so lxask_core's Retriever, validate and explain work on it unchanged.

use std::collections::HashMap;
use std::path::Path;

use lxask_core::validate::Catalog;
use lxask_core::Error;
use rusqlite::Connection;

use crate::catalogue::{Catalogue, Tool};

pub const INDEX_FILENAME: &str = "secask.sqlite";

/// The retriever reads these exact schemas (src/lxask/index.py); do not change the shape.
const SCHEMA: [&str; 2] = [
    "CREATE VIRTUAL TABLE docs USING fts5(cmd, title, body, source UNINDEXED, tokenize = 'porter unicode61')",
    "CREATE VIRTUAL TABLE pages USING fts5(cmd, text, prior UNINDEXED, tokenize = 'porter unicode61')",
];

const EMBEDDINGS_SCHEMA: &str = "CREATE TABLE embeddings (model TEXT PRIMARY KEY, dim INTEGER NOT NULL, rowids BLOB NOT NULL, vectors BLOB NOT NULL)";

const META_SCHEMA: &str = "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID";

/// Embedder matching lxask_core::retrieve::Embed, kept structural so this crate needs no
/// llama dependency.
pub type Embed<'a> = dyn FnMut(&[String]) -> Result<Vec<Vec<f32>>, Error> + 'a;

/// True when the index is missing or was built from other catalogue data.
pub fn needs_build(path: &Path, hash: u64) -> bool {
    if !path.exists() {
        return true;
    }
    let Ok(con) = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return true;
    };
    let stored: Option<String> = con
        .query_row("SELECT value FROM meta WHERE key = 'catalogue_hash'", [], |r| r.get(0))
        .ok();
    stored.as_deref() != Some(&hash.to_string())
}

/// Scale the catalogue's 0..1 commonness into the range lxask's retriever expects, where
/// 1.0 is neutral, above is common and below is obscure.
fn scaled_prior(prior: f64) -> f64 {
    0.4 + prior * 1.6
}

/// Write the whole index: documentation rows, the validation catalogue, embeddings when an
/// embedder is given. The caller supplies a fresh staging path and publishes it on
/// success; never unlink an existing database here.
pub fn build(path: &Path, catalogue: &Catalogue, mut embed: Option<&mut Embed>) -> Result<(), Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::File::create_new(path)?;
    let mut con = Connection::open(path)?;
    let tx = con.transaction()?;
    for statement in SCHEMA {
        tx.execute(statement, [])?;
    }
    tx.execute(META_SCHEMA, [])?;
    tx.execute(EMBEDDINGS_SCHEMA, [])?;
    tx.execute("INSERT INTO meta VALUES ('catalogue_hash', ?)", [catalogue.hash().to_string()])?;

    let mut catalog = Catalog::default();
    {
        let mut docs = tx.prepare("INSERT INTO docs (cmd, title, body, source) VALUES (?, ?, ?, ?)")?;
        let mut pages = tx.prepare("INSERT INTO pages (cmd, text, prior) VALUES (?, ?, ?)")?;
        for tool in &catalogue.tools {
            write_tool(&mut docs, &mut pages, &mut catalog, tool)?;
        }
        // workflows are examples of a pseudo-command, so a multi-step request retrieves the
        // recipe alongside the tools it mentions
        for workflow in &catalogue.workflows {
            for step in &workflow.steps {
                docs.execute(rusqlite::params!["workflow", workflow.title, format!("{} — {}", step.cmd, step.purpose), "tldr"])?;
            }
        }
    }
    save_catalog_tx(&tx, &catalog)?;

    // embeddings for every row the retriever reads: anything but the man-style option rows
    if let Some(embed) = embed.as_deref_mut() {
        let mut rows = tx.prepare("SELECT rowid, title, body FROM docs WHERE source != 'man'")?;
        let entries: Vec<(i64, String, String)> = rows
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
            .collect::<Result<_, _>>()?;
        drop(rows);
        let mut rowids: Vec<u8> = Vec::new();
        let mut vectors: Vec<u8> = Vec::new();
        let mut dim = 0usize;
        for chunk in entries.chunks(64) {
            let texts: Vec<String> = chunk.iter().map(|(_, title, body)| format!("{title}: {body}")).collect();
            let embedded = embed(&texts)?;
            for ((rowid, _, _), vector) in chunk.iter().zip(embedded.iter()) {
                rowids.extend_from_slice(&(*rowid as i32).to_le_bytes());
                dim = vector.len();
                for value in vector {
                    vectors.extend_from_slice(&half::f16::from_f32(*value).to_le_bytes());
                }
            }
        }
        if dim > 0 {
            tx.execute("INSERT INTO embeddings (model, dim, rowids, vectors) VALUES ('bge-small', ?, ?, ?)",
                       rusqlite::params![dim as i64, rowids, vectors])?;
        }
    }
    tx.commit()?;
    Ok(())
}


/// One tool into docs/pages rows and the validation catalogue.
fn write_tool(docs: &mut rusqlite::Statement, pages: &mut rusqlite::Statement, catalog: &mut Catalog, tool: &Tool) -> rusqlite::Result<()> {
    let binary = tool.binary.as_str();
    catalog.add_program(binary);
    catalog.summaries.insert(binary.to_string(), tool.description.clone());

    // the verbs a tool takes, both the explicit list and bare-word entries among its args
    let mut verbs: Vec<String> = tool.subcommands.clone();
    for arg in &tool.args {
        for flag in &arg.flags {
            if !flag.starts_with('-') && !verbs.contains(flag) {
                verbs.push(flag.clone());
            }
        }
    }
    let mut pages_for_options: Vec<String> = vec![binary.to_string()];
    for verb in &verbs {
        let page = format!("{binary} {verb}");
        catalog.add_program(&page);
        catalog.add_subcommand(binary, verb);
        catalog.summaries.entry(page.clone()).or_insert_with(|| format!("{} — {} subcommand", tool.description, verb));
        pages_for_options.push(page);
    }

    for example in &tool.examples {
        docs.execute(rusqlite::params![binary, example.title, example.cmd, "tldr"])?;
    }
    docs.execute(rusqlite::params![binary, format!("{} ({})", tool.name, tool.category), tool.description, "summary"])?;
    for error in &tool.errors {
        docs.execute(rusqlite::params![binary, format!("error: {}", error.error), format!("{} — solution: {}", error.error, error.solution), "note"])?;
    }

    for arg in &tool.args {
        let flags: Vec<&String> = arg.flags.iter().filter(|flag| flag.starts_with('-')).collect();
        if flags.is_empty() {
            continue;
        }
        docs.execute(rusqlite::params![binary, flags.iter().map(|f| f.as_str()).collect::<Vec<_>>().join(", "), arg.text, "man"])?;
        for page in &pages_for_options {
            for flag in &flags {
                catalog.options.entry(page.clone()).or_default().insert(flag.to_string(), arg.takes_arg);
                catalog.texts.entry(page.clone()).or_default().insert(flag.to_string(), arg.text.clone());
            }
        }
    }

    // examples feed documented options the way lxask's tldr examples do
    for example in &tool.examples {
        catalog.add_example(&example.cmd);
    }

    let packages: Vec<String> = tool.packages.values().cloned().collect();
    let example_titles: Vec<&str> = tool.examples.iter().take(6).map(|e| e.title.as_str()).collect();
    let text = format!(
        "{} — {}. category: {}. package: {}. {} examples: {}",
        tool.name,
        tool.description,
        tool.category,
        packages.join(" "),
        tool.inputs,
        example_titles.join("; ")
    );
    pages.execute(rusqlite::params![binary, text, scaled_prior(tool.prior)])?;
    Ok(())
}

/// save_catalog opens its own connection; inside our transaction the tables are written here.
fn save_catalog_tx(tx: &Connection, catalog: &Catalog) -> Result<(), Error> {
    for statement in lxask_core::validate::CATALOG_SCHEMA {
        tx.execute(statement, [])?;
    }
    let mut programs: Vec<&String> = catalog.programs.iter().collect();
    programs.sort();
    let mut insert = tx.prepare("INSERT INTO programs VALUES (?, ?)")?;
    for name in programs {
        insert.execute(rusqlite::params![name, catalog.with_subcommands.contains(name) as i64])?;
    }
    let mut summaries: Vec<(&String, &String)> = catalog.summaries.iter().collect();
    summaries.sort();
    let mut insert = tx.prepare("INSERT INTO summaries VALUES (?, ?)")?;
    for (page, summary) in summaries {
        insert.execute(rusqlite::params![page, summary])?;
    }
    let mut pages_sorted: Vec<(&String, &HashMap<String, bool>)> = catalog.options.iter().collect();
    pages_sorted.sort_by(|a, b| a.0.cmp(b.0));
    let mut insert = tx.prepare("INSERT INTO options VALUES (?, ?, ?, ?)")?;
    for (page, flags) in pages_sorted {
        let mut flags: Vec<(&String, &bool)> = flags.iter().collect();
        flags.sort();
        for (flag, takes_argument) in flags {
            let text = catalog.texts.get(page).and_then(|t| t.get(flag)).map(String::as_str).unwrap_or("");
            insert.execute(rusqlite::params![page, flag, *takes_argument as i64, text])?;
        }
    }
    let mut verbs: Vec<(&String, &String)> =
        catalog.subcommands.iter().flat_map(|(program, verbs)| verbs.iter().map(move |verb| (program, verb))).collect();
    verbs.sort();
    let mut insert = tx.prepare("INSERT INTO subcommands VALUES (?, ?)")?;
    for (program, verb) in verbs {
        insert.execute(rusqlite::params![program, verb])?;
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;
    use lxask_core::validate::{check, load_catalog};

    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn test_catalogue() -> Catalogue {
        crate::catalogue::tests::test_catalogue()
    }

    fn build_index() -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("secask-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(INDEX_FILENAME);
        build(&path, &test_catalogue(), None).unwrap();
        path
    }

    #[test]
    fn builds_and_needs_no_rebuild() {
        let path = build_index();
        assert!(path.exists());
        assert!(!needs_build(&path, test_catalogue().hash()));
    }

    #[test]
    fn build_does_not_discard_an_existing_index() {
        let path = build_index();
        let before = std::fs::read(&path).unwrap();
        assert!(build(&path, &test_catalogue(), None).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn fts_tables_have_rows() {
        let path = build_index();
        let con = Connection::open(&path).unwrap();
        let docs: i64 = con.query_row("SELECT count(*) FROM docs", [], |r| r.get(0)).unwrap();
        let pages: i64 = con.query_row("SELECT count(*) FROM pages", [], |r| r.get(0)).unwrap();
        assert!(docs > 600, "only {docs} docs rows");
        assert!(pages >= 60, "only {pages} pages rows");
    }

    #[test]
    fn catalogue_round_trips() {
        let path = build_index();
        let catalog = load_catalog(&path).expect("a catalogue");
        assert!(catalog.programs.contains("nmap"));
        assert!(catalog.programs.contains("hashcat"));
        // -p on nmap takes a port range argument; -sV does not
        assert_eq!(catalog.options["nmap"]["-p"], true);
        assert_eq!(catalog.options["nmap"]["-sV"], false);
        assert!(catalog.texts["nmap"]["-sV"].contains("service"));
    }

    #[test]
    fn validation_accepts_documented_and_rejects_invented() {
        let path = build_index();
        let catalog = load_catalog(&path).unwrap();
        let fine = check("nmap -sV -sC -oN scan.txt 192.168.1.0/24", &catalog, true);
        assert!(fine.is_empty(), "documented nmap scan flagged: {fine:?}");
        let bad = check("nmap --obliterate 192.168.1.1", &catalog, true);
        assert!(bad.iter().any(|i| i.kind == "undocumented-option"), "invented flag accepted");
        let unknown = check("fakescanner -x target", &catalog, true);
        assert!(unknown.iter().any(|i| i.kind == "unknown-program"));
    }

    #[test]
    fn subcommand_tools_validate_verbs() {
        let path = build_index();
        let catalog = load_catalog(&path).unwrap();
        let fine = check("gobuster dir -u http://x -w list.txt", &catalog, true);
        assert!(fine.is_empty(), "gobuster dir flagged: {fine:?}");
    }

    #[test]
    fn hash_mismatch_triggers_rebuild() {
        let path = build_index();
        let con = Connection::open(&path).unwrap();
        con.execute("UPDATE meta SET value = 'stale' WHERE key = 'catalogue_hash'", []).unwrap();
        drop(con);
        assert!(needs_build(&path, test_catalogue().hash()));
    }
}
