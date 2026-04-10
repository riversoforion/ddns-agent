use chrono::Utc;
use std::process::Command;

fn main() {
    // Rerun when the git commit or branch changes.
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/refs/heads/");
    // Rerun when moving between local and CI environments, or when the tag changes.
    println!("cargo:rerun-if-env-changed=CI");
    println!("cargo:rerun-if-env-changed=GITHUB_REF");

    let timestamp = Utc::now().format("%Y-%m-%d %H:%M UTC").to_string();
    println!("cargo:rustc-env=BUILD_TIMESTAMP={timestamp}");

    let is_ci = std::env::var("CI").map(|v| v == "true").unwrap_or(false);

    if is_ci {
        // CI build: bare version + commit hash. If this is a tag build, extract
        // any pre-release suffix from the tag (e.g. v1.0.0-alpha.1 → -alpha.1).
        let hash = git(&["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "unknown".to_string());

        let prerelease_suffix = std::env::var("GITHUB_REF")
            .ok()
            .and_then(|r| r.strip_prefix("refs/tags/v").map(str::to_string))
            .and_then(|tag_version| {
                let cargo_version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
                tag_version
                    .strip_prefix(cargo_version.as_str())
                    .map(str::to_string)
            })
            .unwrap_or_default();

        println!("cargo:rustc-env=VERSION_SUFFIX={prerelease_suffix}");
        println!("cargo:rustc-env=VERSION_LABEL=commit: {hash}");
    } else {
        // Local build: append -dev, show branch name instead of commit hash.
        let branch = git(&["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap_or_else(|| "unknown".to_string());

        println!("cargo:rustc-env=VERSION_SUFFIX=-dev");
        println!("cargo:rustc-env=VERSION_LABEL=branch: {branch}");
    }
}

fn git(args: &[&str]) -> Option<String> {
    Command::new("git")
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
}
