//! mor-publish — SSH publisher plugin for MorWebsite Editor.
//!
//! Publishes an opened website project to any SSH host (Hostinger defaults
//! baked in) by exporting a fresh `mor-theme.css`/`mor-theme.js` through the
//! editor's own compiler (`mor_website_core`) and then delegating transport
//! to `rsync` over `ssh` — battle-tested delta upload, resumable, and your
//! existing SSH keys/agent/password prompts just work.
//!
//! Nested CMS installs (MediaWiki, WordPress, …) under the project root are
//! excluded by default so a publish cannot overwrite a subdomain app.

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use mor_website_core::website::publish_protect::{
    protect_summary, publish_excludes, validate_remote_dir,
};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

const CONFIG_FILE: &str = "mor-publish.toml";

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
    /// Protected dirs (wiki/, …) are never deleted.
    #[serde(default)]
    delete: bool,
    /// Also upload well-known protect dirs (`wiki/`, `wordpress/`, …).
    /// Folders with LocalSettings.php / wp-config.php and `.morignore`
    /// entries stay excluded either way.
    #[serde(default)]
    sync_protected: bool,
    /// Optional private key path (e.g. ~/.ssh/id_ed25519). Empty = ssh default.
    #[serde(default)]
    identity_file: String,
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

# Extra excludes (rsync patterns). Always excluded automatically:
#   .git, node_modules, mor-publish.toml, .env
#   wiki/, wordpress/, mediawiki/, wp/, blog/  (subdomain / CMS installs)
#   any top-level folder with LocalSettings.php or wp-config.php
#   paths listed in .morignore
# exclude = ["drafts/"]

# Optional private key (recommended). Never put your Hostinger password here —
# add the matching .pub key in hPanel → SSH Access → SSH keys.
# identity_file = "~/.ssh/id_ed25519"

# DANGEROUS: also upload well-known protect dirs (wiki/, wordpress/, …).
# Marker-based installs and .morignore still stay excluded.
# sync_protected = true

# Delete remote files missing locally. Leave off unless the remote dir is
# fully managed by this project. Protected dirs are never deleted.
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
    validate_remote_dir(&cfg.remote_dir).map_err(|e| anyhow::anyhow!(e))?;
    Ok(cfg)
}

fn expand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{home}/{rest}");
        }
    }
    path.to_string()
}

fn ssh_remote_shell(cfg: &PublishConfig) -> String {
    // Keys only — never fall back to password prompts (secure + non-interactive).
    let mut ssh = format!(
        "ssh -p {} -o BatchMode=yes -o PasswordAuthentication=no \
         -o KbdInteractiveAuthentication=no -o PreferredAuthentications=publickey \
         -o PubkeyAuthentication=yes -o ConnectTimeout=15",
        cfg.port
    );
    if !cfg.identity_file.trim().is_empty() {
        let id = expand_tilde(cfg.identity_file.trim());
        ssh.push_str(&format!(" -i {id} -o IdentitiesOnly=yes"));
    }
    ssh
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
        ssh_remote_shell(cfg),
    ];
    if dry_run {
        args.push("--dry-run".into());
    }
    if cfg.delete {
        args.push("--delete".into());
    }
    for pat in publish_excludes(project, &cfg.exclude, cfg.sync_protected) {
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

    println!("{}", protect_summary(&project, cfg.sync_protected));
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
    fn rsync_args_shape_and_protect() {
        let dir = std::env::temp_dir().join(format!("mor_publish_cli_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let args = rsync_args(&cfg(), &dir, true);
        assert_eq!(args[0], "rsync");
        assert!(args.contains(&"--dry-run".to_string()));
        assert!(!args.contains(&"--delete".to_string()), "delete must be opt-in");
        assert!(args.contains(&"-e".to_string()));
        assert!(
            args.iter().any(|a| a.starts_with("ssh -p 65002")),
            "hostinger port default: {args:?}"
        );
        assert!(args.contains(&"--exclude=.git".to_string()));
        assert!(args.contains(&"--exclude=mor-publish.toml".to_string()));
        assert!(args.contains(&"--exclude=wiki/".to_string()), "wiki protected: {args:?}");
        assert!(args.contains(&"--exclude=drafts/".to_string()));
        assert_eq!(
            args[args.len() - 1],
            "u1234@ssh.hostinger.com:domains/x.com/public_html/"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_defaults_and_template_parse() {
        let c = cfg();
        assert_eq!(c.port, 65002);
        assert!(!c.delete);
        assert!(!c.sync_protected);
        // The init template (with placeholders) must itself be valid config.
        let t: PublishConfig = toml::from_str(CONFIG_TEMPLATE).unwrap();
        assert_eq!(t.host, "ssh.hostinger.com");
    }
}
