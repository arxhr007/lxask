//! What this machine is and which catalogue tools it already has: the distribution from
//! /etc/os-release, the architecture, and a PATH scan for each tool's binary. Nothing is
//! installed and nothing is executed except the PATH lookup itself.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::catalogue::Tool;

/// What SecAsk knows about the machine it is answering on.
#[derive(Default)]
pub struct Environment {
    /// os-release ID, e.g. "kali", "ubuntu", "arch"; "linux" when unknown
    pub distro: String,
    /// the package family used for install hints: "debian", "arch" or "fedora"
    pub family: String,
    pub arch: &'static str,
    /// catalogue binary -> whether it is on PATH
    pub installed: HashMap<String, bool>,
}

impl Environment {
    pub fn is_installed(&self, binary: &str) -> bool {
        self.installed.get(binary).copied().unwrap_or(false)
    }

    /// The install hint for a missing tool on this distribution, e.g. "apt install nmap".
    pub fn install_hint(&self, tool: &Tool) -> Option<String> {
        let package = tool.packages.get(&self.family).or_else(|| tool.packages.get("debian"))?;
        let manager = match self.family.as_str() {
            "arch" => "pacman -S",
            "fedora" => "dnf install",
            _ => "apt install",
        };
        Some(format!("sudo {manager} {package}"))
    }

    pub fn installed_tools(&self) -> Vec<String> {
        let mut found: Vec<String> = self.installed.iter().filter(|(_, yes)| **yes).map(|(binary, _)| binary.clone()).collect();
        found.sort();
        found
    }

    pub fn missing_tools(&self) -> Vec<String> {
        let mut missing: Vec<String> = self.installed.iter().filter(|(_, yes)| !**yes).map(|(binary, _)| binary.clone()).collect();
        missing.sort();
        missing
    }
}

/// Parse /etc/os-release text into (ID, ID_LIKE words).
pub fn parse_os_release(text: &str) -> (String, Vec<String>) {
    let mut id = String::new();
    let mut id_like: Vec<String> = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim_matches('"').trim_matches('\'');
        match key {
            "ID" => id = value.to_string(),
            "ID_LIKE" => id_like = value.split_whitespace().map(str::to_string).collect(),
            _ => {}
        }
    }
    (id, id_like)
}

/// The package family of a distribution from its ID and ID_LIKE: Kali and Parrot are
/// Debian derivatives, so they share the debian package names.
pub fn family_of(id: &str, id_like: &[String]) -> String {
    let debianish = ["debian", "ubuntu", "kali", "parrot", "linuxmint", "pop"];
    let archish = ["arch", "manjaro", "endeavouros"];
    let fedoraish = ["fedora", "rhel", "centos", "rocky", "almalinux"];
    let all: Vec<&str> = std::iter::once(id).chain(id_like.iter().map(String::as_str)).collect();
    for name in &all {
        if debianish.contains(name) {
            return "debian".to_string();
        }
        if archish.contains(name) {
            return "arch".to_string();
        }
        if fedoraish.contains(name) {
            return "fedora".to_string();
        }
    }
    // unknown distributions most often have apt in the secask audience; the catalogue's
    // debian names are also the most complete
    "debian".to_string()
}

/// Whether `binary` is an executable file in one of the PATH directories.
pub fn on_path(binary: &str) -> bool {
    on_path_in(binary, &path_dirs())
}

fn path_dirs() -> Vec<PathBuf> {
    std::env::var_os("PATH").map(|value| std::env::split_paths(&value).collect()).unwrap_or_default()
}

/// The filenames of one directory, once. Checking every catalogue binary with a stat
/// of its own multiplies PATH directories by tools, and where PATH holds directories
/// answered over a slow bridge — WSL appends dozens of Windows mounts, each stat a
/// round trip — that product is tens of seconds. One listing per directory is a fixed
/// few dozen reads on any system.
fn listing(dir: &Path) -> std::collections::HashSet<String> {
    std::fs::read_dir(dir)
        .map(|entries| entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok()).collect())
        .unwrap_or_default()
}

/// The same test against explicit directories, for tests.
pub fn on_path_in(binary: &str, dirs: &[PathBuf]) -> bool {
    dirs.iter().any(|dir| listing(dir).contains(binary))
}

fn scan(catalogue: &crate::catalogue::Catalogue, dirs: &[PathBuf]) -> HashMap<String, bool> {
    let listings: Vec<std::collections::HashSet<String>> = dirs.iter().map(|dir| listing(dir)).collect();
    catalogue
        .tools
        .iter()
        .map(|tool| (tool.binary.clone(), listings.iter().any(|names| names.contains(&tool.binary))))
        .collect()
}

/// Scan the machine: os-release, architecture, PATH for every catalogue binary.
pub fn detect(catalogue: &crate::catalogue::Catalogue) -> Environment {
    let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let (id, id_like) = parse_os_release(&text);
    let family = family_of(&id, &id_like);
    let installed = scan(catalogue, &path_dirs());
    Environment {
        distro: if id.is_empty() { "linux".to_string() } else { id },
        family,
        arch: std::env::consts::ARCH,
        installed,
    }
}

/// The same scan with explicit inputs, for tests.
pub fn detect_with(os_release: &str, dirs: &[PathBuf], catalogue: &crate::catalogue::Catalogue) -> Environment {
    let (id, id_like) = parse_os_release(os_release);
    let family = family_of(&id, &id_like);
    let installed = scan(catalogue, dirs);
    Environment { distro: if id.is_empty() { "linux".into() } else { id }, family, arch: std::env::consts::ARCH, installed }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_os_release_variants() {
        let kali = "PRETTY_NAME=\"Kali GNU/Linux Rolling\"\nNAME=\"Kali GNU/Linux\"\nID=kali\nID_LIKE=debian\n";
        assert_eq!(parse_os_release(kali).0, "kali");
        assert_eq!(family_of("kali", &["debian".into()]), "debian");

        let parrot = "NAME=\"Parrot OS\"\nID=parrot\nID_LIKE=debian\n";
        assert_eq!(parse_os_release(parrot).0, "parrot");
        assert_eq!(family_of("parrot", &["debian".into()]), "debian");

        let _arch = "NAME=\"Arch Linux\"\nID=arch\n";
        assert_eq!(family_of("arch", &[]), "arch");

        let _fedora = "NAME=\"Fedora Linux\"\nID=fedora\n";
        assert_eq!(family_of("fedora", &[]), "fedora");

        let _nobara = "ID=nobara\nID_LIKE=\"fedora\"\n";
        assert_eq!(family_of("nobara", &["fedora".into()]), "fedora");

        let _ubuntu = "ID=ubuntu\nID_LIKE=debian\n";
        assert_eq!(family_of("ubuntu", &["debian".into()]), "debian");
    }

    #[test]
    fn path_detection_uses_real_files() {
        let dir = std::env::temp_dir().join(format!("secask-path-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("nmap"), "#!/bin/sh\n").unwrap();
        assert!(on_path_in("nmap", &[dir.clone()]));
        assert!(!on_path_in("hashcat", &[dir.clone()]));
        assert!(!on_path_in("nmap", &[]));
    }

    #[test]
    fn environment_reports_installed_and_missing() {
        let dir = std::env::temp_dir().join(format!("secask-env-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("nmap"), "#!/bin/sh\n").unwrap();
        let env = detect_with("ID=kali\nID_LIKE=debian\n", &[dir], &crate::catalogue::tests::test_catalogue());
        assert_eq!(env.family, "debian");
        assert!(env.is_installed("nmap"));
        assert!(!env.is_installed("hashcat"));
        assert!(env.installed_tools().contains(&"nmap".to_string()));
        let hint = env.install_hint(crate::catalogue::tests::test_catalogue().by_binary("nmap").unwrap()).unwrap();
        assert_eq!(hint, "sudo apt install nmap");
    }
}
