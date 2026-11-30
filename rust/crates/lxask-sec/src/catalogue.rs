//! The curated cybersecurity tool catalogue. It is an optional download, not part of
//! the binary: `lxask sec --install` fetches secask-pack.json (see scripts/secask_pack.py).
//! Source of truth: `secask/tools/*.json` in the repository; see secask/README.md for the
//! schema. Flags and descriptions come from the tools' own documentation only.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Arg {
    pub flags: Vec<String>,
    #[serde(default)]
    pub takes_arg: bool,
    pub text: String,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Example {
    pub title: String,
    pub cmd: String,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct ErrorFix {
    pub error: String,
    pub solution: String,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Tool {
    pub name: String,
    pub binary: String,
    pub category: String,
    #[serde(default = "half")]
    pub prior: f64,
    pub description: String,
    #[serde(default)]
    pub packages: BTreeMap<String, String>,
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

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct WorkflowStep {
    pub cmd: String,
    pub purpose: String,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Workflow {
    pub title: String,
    pub goal: String,
    pub steps: Vec<WorkflowStep>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Serialize, Debug, Clone)]
pub struct Catalogue {
    pub tools: Vec<Tool>,
    pub workflows: Vec<Workflow>,
}

#[derive(Deserialize, Serialize)]
struct ToolFile {
    tools: Vec<Tool>,
}

#[derive(Deserialize, Serialize)]
struct WorkflowFile {
    workflows: Vec<Workflow>,
}

impl Catalogue {
    /// The whole catalogue parsed from one JSON document: {"tools": [...], "workflows": [...]},
    /// the shape scripts/secask_pack.py writes.
    pub fn load_pack(text: &str) -> Result<Catalogue, String> {
        #[derive(Deserialize)]
        struct Pack {
            tools: Vec<Tool>,
            #[serde(default)]
            workflows: Vec<Workflow>,
        }
        let pack: Pack = serde_json::from_str(text).map_err(|e| format!("invalid secask pack: {e}"))?;
        Ok(Catalogue { tools: pack.tools, workflows: pack.workflows })
    }

    /// The pack file at `path`.
    pub fn load_pack_file(path: &Path) -> Result<Catalogue, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Catalogue::load_pack(&text)
    }

    /// Every *.json file of a directory laid out like the repository's secask/tools — the
    /// development source of truth, used by the tests.
    pub fn load_dir(dir: &Path) -> Result<Catalogue, String> {
        let mut tools = Vec::new();
        let mut workflows = Vec::new();
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .collect();
        names.sort();
        for path in names {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            if path.file_name().is_some_and(|name| name == "workflows.json") {
                let file: WorkflowFile = serde_json::from_str(&text).map_err(|e| format!("invalid {}: {e}", path.display()))?;
                workflows.extend(file.workflows);
            } else {
                let file: ToolFile = serde_json::from_str(&text).map_err(|e| format!("invalid {}: {e}", path.display()))?;
                tools.extend(file.tools);
            }
        }
        Ok(Catalogue { tools, workflows })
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

    /// A hash of the catalogue's content, so an index built from older data is rebuilt.
    /// Hashes the parsed data, not the file bytes, so the pack and the source directory
    /// agree.
    pub fn hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(self).unwrap_or_default().hash(&mut hasher);
        hasher.finish()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The catalogue source files of the repository, secask/tools next to the crates.
    pub fn test_catalogue() -> Catalogue {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../secask/tools");
        Catalogue::load_dir(&dir).expect("repository secask tool files are valid")
    }

    #[test]
    fn every_embedded_file_parses() {
        let catalogue = test_catalogue();
        assert!(catalogue.tools.len() >= 60, "only {} tools", catalogue.tools.len());
        assert!(catalogue.workflows.len() >= 8);
    }

    #[test]
    fn every_tool_is_complete() {
        for tool in &test_catalogue().tools {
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
        for tool in &test_catalogue().tools {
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
            assert!(test_catalogue().by_binary(binary).is_some(), "{binary} missing from the catalogue");
        }
    }

}
