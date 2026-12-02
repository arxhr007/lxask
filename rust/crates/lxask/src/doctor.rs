use crate::{config, server};
use std::process::ExitCode;

pub fn run() -> ExitCode {
    let remote = config::remote_server().is_some();
    let profile = if config::explain_only() {
        "explain-only"
    } else {
        "full"
    };
    println!(
        "lxask {} ({}/{})\nInstall profile: {profile}",
        server::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let mode = if remote {
        "remote"
    } else if config::serve_auto() {
        "local, auto-start"
    } else {
        "local, on demand"
    };
    println!("Server: {mode}");
    let index = config::index_path();
    let catalog = index.is_file() && config::catalog(&index).is_some();
    println!(
        "Index: {} ({})",
        index.display(),
        if catalog {
            "readable"
        } else {
            "missing or unreadable"
        }
    );
    let model = std::fs::File::open(config::model_path())
        .and_then(|f| f.metadata())
        .is_ok_and(|m| m.is_file());
    for (name, present) in [
        ("Generation model", model),
        ("Embedding model", config::embed_model_path().is_file()),
        (
            "Restriction adapter",
            config::adapter_path().is_some_and(|p| p.is_file()),
        ),
        (
            "Precision adapter",
            config::precision_adapter_path().is_some_and(|p| p.is_file()),
        ),
    ] {
        println!(
            "{name}: {}",
            if present { "available" } else { "unavailable" }
        );
    }
    if !remote && profile == "full" && (!config::embed_model_path().is_file()
        || config::adapter_path().is_none() || config::precision_adapter_path().is_none()) {
        println!("To restore optional model assets, run sh install.sh --full. Check adapter overrides if one is disabled.");
    }
    if remote {
        if config::token().is_none() {
            eprintln!("Set LXASK_TOKEN to the token from the configured server.");
            return ExitCode::FAILURE;
        }
    } else if !catalog || (profile == "full" && !model) {
        let arg = if profile == "full" {
            "--full"
        } else {
            "--explain-only"
        };
        eprintln!("Repair this install: sh install.sh {arg}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
