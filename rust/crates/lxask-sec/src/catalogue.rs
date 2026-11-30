//! The curated cybersecurity tool catalogue, embedded into the binary at compile time.
//! Source of truth: `secask/tools/*.json` in the repository; see secask/README.md for the
//! schema. Flags and descriptions come from the tools' own documentation only.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

/// The embedded catalogue files: every JSON document under secask/tools. workflows.json has
/// the multi-tool recipes; everything else is one category's tools.
const FILES: &[&str] = &[
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/recon.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/activedirectory.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/pivoting.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/web.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/password.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/reversing.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/forensics.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/network.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/wireless.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/exploit.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/osint.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/support.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/auxiliary.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/coreutils.json")),
];

const WORKFLOWS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../secask/tools/workflows.json"));

#[derive(Deserialize, Debug, Clone)]
pub struct Arg {
    pub flags: Vec<String>,
    #[serde(default)]
    pub takes_arg: bool,
    pub text: String,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Example {
    pub title: String,
    pub cmd: String,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct ErrorFix {
    pub error: String,
    pub solution: String,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Tool {
    pub name: String,
    pub binary: String,
    pub category: String,
    #[serde(default = "half")]
    pub prior: f64,
    pub description: String,
    #[serde(default)]
    pub packages: HashMap<String, String>,
    #[serde(default)]
    pub args: Vec<Arg>,
    #[serde(default)]
    pub subcommands: Vec<String>,
    #[serde(default)]
    pub examples: Vec<Example>,
    #[serde(default)]
    pub inputs: String,
    #[serde(default)]
    pub outputs: String,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub errors: Vec<ErrorFix>,
    #[serde(default)]
    pub related: Vec<String>,
    #[serde(default)]
    pub refs: Vec<String>,
}

fn half() -> f64 {
    0.5
}

#[derive(Deserialize, Debug, Clone)]
pub struct WorkflowStep {
    pub cmd: String,
    pub purpose: String,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Workflow {
    pub title: String,
    pub goal: String,
    pub steps: Vec<WorkflowStep>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug)]
pub struct Catalogue {
    pub tools: Vec<Tool>,
    pub workflows: Vec<Workflow>,
}

#[derive(Deserialize)]
struct ToolFile {
    tools: Vec<Tool>,
}

#[derive(Deserialize)]
struct WorkflowFile {
    workflows: Vec<Workflow>,
}

impl Catalogue {
    /// The whole catalogue parsed from the embedded files. Panics only when a file that
    /// compiled in is invalid, which the crate's tests catch.
    pub fn load() -> Catalogue {
        let mut tools = Vec::new();
        for text in FILES {
            let file: ToolFile = serde_json::from_str(text).expect("embedded secask tool file is valid JSON");
            tools.extend(file.tools);
        }
        let workflows: WorkflowFile = serde_json::from_str(WORKFLOWS).expect("embedded secask workflows file is valid JSON");
        Catalogue { tools, workflows: workflows.workflows }
    }

    pub fn by_binary(&self, binary: &str) -> Option<&Tool> {
        self.tools.iter().find(|tool| tool.binary == binary)
    }

    pub fn category(&self, category: &str) -> Vec<&Tool> {
        self.tools.iter().filter(|tool| tool.category == category).collect()
    }

    pub fn categories(&self) -> Vec<String> {
        let mut seen: Vec<String> = Vec::new();
        for tool in &self.tools {
            if !seen.contains(&tool.category) {
                seen.push(tool.category.clone());
            }
        }
        seen
    }

    /// The categories whose tools scan, attack or intrude rather than analyze: what the
    /// authorization note is for.
    pub fn intrusive_categories() -> &'static [&'static str] {
        &["recon", "web", "password", "exploit", "wireless", "activedirectory", "pivoting"]
    }
}

/// The embedded catalogue, parsed once.
pub fn catalogue() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE.get_or_init(Catalogue::load)
}

/// A hash of everything embedded, so an index built from older data is rebuilt.
pub fn catalogue_hash() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for text in FILES {
        text.hash(&mut hasher);
    }
    WORKFLOWS.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_file_parses() {
        let catalogue = catalogue();
        assert!(catalogue.tools.len() >= 60, "only {} tools", catalogue.tools.len());
        assert!(catalogue.workflows.len() >= 8);
    }

    #[test]
    fn every_tool_is_complete() {
        for tool in &catalogue().tools {
            assert!(!tool.description.is_empty(), "{}: no description", tool.binary);
            assert!(!tool.packages.is_empty(), "{}: no packages", tool.binary);
            assert!(!tool.examples.is_empty(), "{}: no examples", tool.binary);
            for arg in &tool.args {
                assert!(!arg.flags.is_empty(), "{}: arg with no flags", tool.binary);
                assert!(!arg.text.is_empty(), "{}: flag {} has no description", tool.binary, arg.flags.join("/"));
            }
            for example in &tool.examples {
                assert!(!example.cmd.is_empty(), "{}: example with no command", tool.binary);
            }
        }
    }

    #[test]
    fn binaries_are_unique() {
        let mut seen: Vec<&str> = Vec::new();
        for tool in &catalogue().tools {
            assert!(!seen.contains(&tool.binary.as_str()), "duplicate binary {}", tool.binary);
            seen.push(&tool.binary);
        }
    }

    #[test]
    fn task_list_is_covered() {
        for binary in [
            "nmap", "masscan", "rustscan", "amass", "subfinder", "assetfinder", "httpx", "naabu",
            "burpsuite", "zaproxy", "sqlmap", "nikto", "gobuster", "ffuf", "feroxbuster", "whatweb",
            "hashcat", "john", "hydra", "cewl",
            "ghidra", "radare2", "cutter", "gdb", "analyzeHeadless", "yara", "binwalk", "upx", "diec",
            "vol", "autopsy", "fls", "foremost", "scalpel", "exiftool", "log2timeline.py",
            "wireshark", "tshark", "tcpdump", "zeek", "suricata",
            "aircrack-ng", "kismet", "bettercap", "wifite",
            "msfconsole", "searchsploit", "pwn", "ROPgadget", "checksec",
            "sherlock", "theHarvester", "maigret", "spiderfoot",
        ] {
            assert!(catalogue().by_binary(binary).is_some(), "{binary} missing from the catalogue");
        }
    }

}
