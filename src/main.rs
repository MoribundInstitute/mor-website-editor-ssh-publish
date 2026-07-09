//! mor-publish — SSH publisher plugin for MorWebsite Editor.
//!
//! Publishes an opened website project to any SSH host (Hostinger defaults
//! baked in) by exporting a fresh `mor-theme.css`/`mor-theme.js` through the
//! editor's own compiler (`mor_website_core`) and then delegating transport
//! to `rsync` over `ssh` — battle-tested delta upload, resumable, and your
//! existing SSH keys/agent/password prompts just work.

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

const CONFIG_FILE: &str = "mor-publish.toml";

/// Never uploaded, on top of user excludes.
const ALWAYS_EXCLUDE: &[&str] = &[".git", ".gitignore", CONFIG_FILE, "node_modules"];

#[derive(Parser)]
#[command(name = "mor-publish", about = "Publish a MorWebsite project over SSH (rsync)")]
struct Cli {
    /// Website project folder (default: current directory)
    #[arg(long, global = true, default_value = ".")]
    project: PathBuf,

    #[command(subcommand)]
    command: Option<Cmd>,

    /// Show what would be uploaded without transferring anything
    #[arg(long)]
    dry_run: bool,

    /// Skip the mor-theme.css re-export and upload the folder as-is
    #[arg(long)]
    no_export: bool,
}

#[derive(Subcommand)]
enum Cmd {
    /// Write a mor-publish.toml template into the project folder
    Init,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PublishConfig {
    /// SSH host, e.g. "ssh.hostinger.com" or "123.45.67.89"
    host: String,
    /// SSH user, e.g. Hostinger's "u123456789"
    user: String,
    /// SSH port — Hostinger uses 65002
    #[serde(default = "default_port")]
    port: u16,
    /// Remote directory the site root maps to, e.g.
    /// "domains/example.com/public_html"
    remote_dir: String,
    /// Extra path patterns to exclude from upload (rsync --exclude syntax)
    #[serde(default)]
    exclude: Vec<String>,
    /// Delete remote files that no longer exist locally. Off by default —
    /// switch on only once you're sure the remote dir is fully Mor-managed.
    #[serde(default)]
    delete: bool,
}

fn default_port() -> u16 {
    65002
}

const CONFIG_TEMPLATE: &str = r#"# mor-publish — SSH publish target for this website project.
# Hostinger: hPanel → Advanced → SSH Access has these values.
host = "ssh.hostinger.com"
port = 65002
user = "u123456789"
remote_dir = "domains/example.com/public_html"

# Extra excludes (rsync patterns). .git, node_modules and this file are
# always excluded.
# exclude = ["drafts/"]

# Delete remote files missing locally. Leave off unless the remote dir is
# fully managed by this project.
# delete = true
"#;

fn load_config(project: &Path) -> Result<PublishConfig> {
    let path = project.join(CONFIG_FILE);
    let raw = std::fs::read_to_string(&path).with_context(|| {
        format!(
            "no {CONFIG_FILE} in {} — run `mor-publish init` there first",
            project.display()
        )
    })?;
    let cfg: PublishConfig =
        toml::from_str(&raw).with_context(|| format!("{} is not valid", path.display()))?;
    if cfg.remote_dir.trim().is_empty() || cfg.remote_dir.trim() == "/" {
        bail!("remote_dir must name a directory (refusing to sync into the account root)");
    }
    Ok(cfg)
}

/// The full rsync argv (program first). Pure — unit-tested below.
fn rsync_args(cfg: &PublishConfig, project: &Path, dry_run: bool) -> Vec<String> {
    let mut args = vec![
        "rsync".into(),
        // -r recurse, -l links, -t times (delta detection), -z compress,
        // -v show transferred files, --progress for big assets
        "-rltzv".into(),
        "--progress".into(),
        "-e".into(),
        format!("ssh -p {}", cfg.port),
    ];
    if dry_run {
        args.push("--dry-run".into());
    }
    if cfg.delete {
        args.push("--delete".into());
    }
    for pat in ALWAYS_EXCLUDE.iter().map(|s| s.to_string()).chain(cfg.exclude.iter().cloned()) {
        args.push(format!("--exclude={pat}"));
    }
    // Trailing slash: sync the *contents* of the project into remote_dir.
    args.push(format!("{}/", project.display()));
    args.push(format!(
        "{}@{}:{}/",
        cfg.user,
        cfg.host,
        cfg.remote_dir.trim_end_matches('/')
    ));
    args
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let project = cli
        .project
        .canonicalize()
        .with_context(|| format!("project folder {} not found", cli.project.display()))?;

    if let Some(Cmd::Init) = cli.command {
        let path = project.join(CONFIG_FILE);
        if path.exists() {
            bail!("{} already exists — edit it instead", path.display());
        }
        std::fs::write(&path, CONFIG_TEMPLATE)?;
        println!("wrote {} — fill in your SSH details, then run `mor-publish`", path.display());
        return Ok(());
    }

    let cfg = load_config(&project)?;

    // Compile mor-theme.css exactly like the editor's Export step, so what ships
    // is always the current config — not a stale mor-theme.css.
    if !cli.no_export {
        let scanned = mor_website_core::website::scan_project(&project)?;
        let config_path = project.join("theme_config.toml");
        let config = if config_path.exists() {
            let raw = std::fs::read_to_string(&config_path)?;
            toml::from_str(&raw)
                .with_context(|| format!("{} is not a valid ThemeConfig", config_path.display()))?
        } else {
            // No project-local config: keep whatever mor-theme.css is already
            // there rather than overwriting it with defaults.
            println!("note: no theme_config.toml in project — skipping mor-theme.css re-export");
            mor_website_core::config::ThemeConfig::default()
        };
        if config_path.exists() {
            let written = mor_website_core::website::export_theme_bundle(&scanned, &config)?;
            println!("exported {}", written.join(" + "));
        }
    }

    let args = rsync_args(&cfg, &project, cli.dry_run);
    println!("→ {}", args.join(" "));
    // Inherit stdio: ssh can prompt for a password / host key as usual.
    let status = Command::new(&args[0])
        .args(&args[1..])
        .status()
        .context("failed to run rsync — is it installed? (pacman -S rsync / apt install rsync)")?;
    if !status.success() {
        bail!("rsync exited with {status}");
    }
    println!(
        "✓ published to {}@{}:{}",
        cfg.user, cfg.host, cfg.remote_dir
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> PublishConfig {
        toml::from_str(
            r#"host = "ssh.hostinger.com"
user = "u1234"
remote_dir = "domains/x.com/public_html/"
exclude = ["drafts/"]"#,
        )
        .unwrap()
    }

    #[test]
    fn rsync_args_shape() {
        let args = rsync_args(&cfg(), Path::new("/site"), true);
        assert_eq!(args[0], "rsync");
        assert!(args.contains(&"--dry-run".to_string()));
        assert!(!args.contains(&"--delete".to_string()), "delete must be opt-in");
        assert!(args.contains(&"-e".to_string()));
        assert!(args.contains(&"ssh -p 65002".to_string()), "hostinger port default");
        assert!(args.contains(&"--exclude=.git".to_string()));
        assert!(args.contains(&"--exclude=mor-publish.toml".to_string()));
        assert!(args.contains(&"--exclude=drafts/".to_string()));
        assert_eq!(args[args.len() - 2], "/site/", "contents-of trailing slash");
        assert_eq!(args[args.len() - 1], "u1234@ssh.hostinger.com:domains/x.com/public_html/");
    }

    #[test]
    fn config_defaults_and_template_parse() {
        let c = cfg();
        assert_eq!(c.port, 65002);
        assert!(!c.delete);
        // The init template (with placeholders) must itself be valid config.
        let t: PublishConfig = toml::from_str(CONFIG_TEMPLATE).unwrap();
        assert_eq!(t.host, "ssh.hostinger.com");
    }
}
