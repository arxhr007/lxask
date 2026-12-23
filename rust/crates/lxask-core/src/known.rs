//! Requests with one settled answer, written here rather than by the model: pointing a
//! tool at a proxy. Each tool keeps the setting in a place of its own, and the model
//! mixes them up (`export http_proxy=...` for Docker, whose daemon never reads it).
//! Anything but a plain request to set one (removing it, asking about it, logging in to
//! it, doing something else as well) is left to the model.

use crate::py::{group_or_empty, LazyRe};
use crate::re;

const PLACEHOLDER: &str = "http://proxy.example.com:8080";

static PROXY: LazyRe = re!(r"(?<![\w./-])prox(?:y|ies)(?![\w-]|\.\w)", "i");
static SETTING: LazyRe = re!(
    r"\b(?:set(?:ting)?(?:\s+up)?|setup|configure|config|add|enable|use|using|make|tell|let|have|put|point|route|run|go|goes|pull|install)\b",
    "i"
);
// What makes it another request, or more than this one.
static OTHERWISE: LazyRe = re!(
    concat!(
        r"\b(?:un-?set|remove|delete|clear|disable|stop|turn\s+off|without|don'?t|do\s+not|never|no|not|instead|bypass|except|exclud\w*|ignor\w*|",
        r"show|see|view|print|list|display|check|test|verify|find|what|which|why|when|where|is|are|does|did|",
        r"user(?:name)?|password|auth\w*|credentials?|login|socks\w*|reverse|server|port-?forward\w*|tunnel\w*|jump|ssh|",
        r"build|script|image|container|compose|then|after|before|also|restart|nginx|apache2?|haproxy|squid|registry|mirror|temporar\w*|once|only)\b|[;|&]|\band\b(?!\s+https?\b)"
    ),
    "i"
);
static ADDRESS: LazyRe = re!(r"(?<![\w.@/-])((?:https?://)?(?:[A-Za-z0-9](?:[\w-]*[A-Za-z0-9])?\.)*[A-Za-z0-9](?:[\w-]*[A-Za-z0-9])?:\d{2,5})/?(?![\w/@:])", "i");
static ANY_URL: LazyRe = re!(r"\bhttps?://\S+", "i");

static APT: LazyRe = re!(r"\bapt(?:-get)?\b", "i");
static DNF: LazyRe = re!(r"\b(?:dnf|yum)\b", "i");
static PIP: LazyRe = re!(r"\bpip3?\b", "i");
static NPM: LazyRe = re!(r"\bnpm\b", "i");
static GIT: LazyRe = re!(r"\bgit\b", "i");
static DOCKER: LazyRe = re!(r"\bdocker\b", "i");
static SYSTEM_WIDE: LazyRe = re!(r"\bsystem[\s-]*wide\b|\b(?:all|every)\s+users?\b|/etc/environment\b|\bwhole\s+system\b", "i");
static SHELL: LazyRe = re!(r"\b(?:this|my|the|current)\s+(?:\w+\s+)?(?:shell|terminal|session)\b", "i");
// `pip install requests through the proxy`: for that one command, not for good
static INSTALLING: LazyRe = re!(r"\binstall\b", "i");

/// The command for `question`, when it is one of these requests and nothing more.
pub fn command(question: &str) -> Option<String> {
    if !PROXY.is_match(question) || !SETTING.is_match(question) || OTHERWISE.is_match(question) {
        return None;
    }
    let address = match ADDRESS.search(question) {
        Some(caps) => {
            let written = group_or_empty(&caps, 1);
            if written.contains("://") { written.to_string() } else { format!("http://{written}") }
        }
        // an address of another kind (with a user in it, without a port) is not ours to guess
        None if ANY_URL.is_match(question) => return None,
        None => PLACEHOLDER.to_string(),
    };
    let tools = [&APT, &DNF, &PIP, &NPM, &GIT, &DOCKER, &SYSTEM_WIDE, &SHELL];
    let mut named = (0..tools.len()).filter(|&i| tools[i].is_match(question));
    let (tool, None) = (named.next()?, named.next()) else { return None };
    if INSTALLING.is_match(question) {
        return None;
    }
    Some(match tool {
        0 => format!(
            r#"printf 'Acquire::http::Proxy "%s";\nAcquire::https::Proxy "%s";\n' {address} {address} | sudo tee /etc/apt/apt.conf.d/95proxy"#
        ),
        1 => format!("echo 'proxy={address}' | sudo tee -a /etc/dnf/dnf.conf"),
        2 => format!("pip config set global.proxy {address}"),
        3 => format!("npm config set proxy {address} && npm config set https-proxy {address}"),
        4 => format!("git config --global http.proxy {address}"),
        5 => format!(
            concat!(
                "sudo mkdir -p /etc/systemd/system/docker.service.d && ",
                r#"printf '[Service]\nEnvironment="HTTP_PROXY=%s" "HTTPS_PROXY=%s"\n' {0} {0} | sudo tee /etc/systemd/system/docker.service.d/http-proxy.conf && "#,
                "sudo systemctl daemon-reload && sudo systemctl restart docker"
            ),
            address
        ),
        6 => format!(r"printf 'http_proxy=%s\nhttps_proxy=%s\n' {address} {address} | sudo tee -a /etc/environment"),
        _ => format!("export http_proxy={address} https_proxy={address}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_tool_gets_its_own_setting() {
        for (question, expected) in [
            ("set a proxy for apt", "Acquire::http::Proxy"),
            ("make apt use the proxy http://10.0.0.1:3128", "' http://10.0.0.1:3128 http://10.0.0.1:3128 | sudo tee /etc/apt/apt.conf.d/"),
            ("set a proxy for npm", "npm config set proxy http://proxy.example.com:8080 && npm config set https-proxy"),
            ("configure pip to go through proxy.corp:8080 as a proxy", "pip config set global.proxy http://proxy.corp:8080"),
            ("set the git proxy to http://proxy.corp:3128", "git config --global http.proxy http://proxy.corp:3128"),
            ("make docker pull through an http proxy", "docker.service.d/http-proxy.conf"),
            ("set an http proxy system-wide for all users", "/etc/environment"),
            ("set an http proxy for this shell session", "export http_proxy=http://proxy.example.com:8080 https_proxy="),
            ("set an http and https proxy for dnf", "/etc/dnf/dnf.conf"),
        ] {
            let command = command(question).unwrap_or_else(|| panic!("{question}"));
            assert!(command.contains(expected), "{question}: {command}");
        }
    }

    #[test]
    fn anything_else_is_left_to_the_model() {
        for question in [
            "add a proxy", "remove the proxy from git", "show the proxy npm uses", "why does apt ignore my proxy",
            "set a proxy for git and npm", "set a proxy for apt then update", "pip install requests through the proxy http://proxy.corp:8080",
            "set a git proxy with user bob and password x", "make apt use http://bob:pw@proxy.corp:8080 as a proxy",
            "use a socks proxy for git", "set up nginx as a reverse proxy", "find files named proxy.conf for git",
            "install a package with apt", "set a proxy for docker build", "make git use http://proxy.corp as proxy",
        ] {
            assert_eq!(command(question), None, "{question}");
        }
    }
}
