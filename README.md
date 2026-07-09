# mor-publish — SSH publisher plugin for MorWebsite Editor

One command from your website project folder to your host over SSH.
Built for [Hostinger](https://www.hostinger.com) defaults (port 65002,
`domains/<site>/public_html`), works with any SSH host.

It re-exports the theme through the editor's own compiler
(`mor_website_core`) so the uploaded `mor-theme.css`/`mor-theme.js` always
match your current config, then hands transport to `rsync` over `ssh` —
delta upload, resumable, and your existing SSH keys / agent / password
prompt work untouched.

## Setup

```sh
cargo install --path .        # or: cargo build --release
cd /path/to/your/website
mor-publish init              # writes mor-publish.toml
$EDITOR mor-publish.toml      # fill in host/user/remote_dir
```

Hostinger values live in **hPanel → Advanced → SSH Access**. Add your key
there (or you'll get a password prompt each publish):

```toml
host = "ssh.hostinger.com"
port = 65002
user = "u123456789"
remote_dir = "domains/example.com/public_html"
```

## Publish

```sh
mor-publish --dry-run    # see what would upload
mor-publish              # export theme + rsync the project up
```

Flags: `--project DIR` (run from anywhere), `--no-export` (skip theme
recompile), `--dry-run`. Set `delete = true` in the config to remove remote
files you've deleted locally — off by default on purpose.

`.git`, `node_modules`, and `mor-publish.toml` are never uploaded; add more
patterns via `exclude = [...]`.

## Requirements

`rsync` and `ssh` on your machine (any Linux/macOS has them;
`pacman -S rsync` / `apt install rsync` otherwise). The editor repo checked
out as a sibling directory (`../mor_website_editor`) — this crate uses its
compiler as a path dependency.
