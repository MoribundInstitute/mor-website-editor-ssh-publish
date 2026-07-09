# mor-website-theme-editor-ssh-publish

SSH publisher plugin for
[**MorWebsite Editor**](https://github.com/MoribundInstitute), the Rust/Dioxus
visual theme editor for hand-rolled websites. One command (`mor-publish`)
from your opened website project folder to your host over SSH — built for
[Hostinger](https://www.hostinger.com) defaults (port 65002,
`domains/<site>/public_html`), works with any SSH host.

It picks up where the editor's **Export** tab ends: step 1 of that tab writes
`mor-theme.css`/`mor-theme.js` into the project; `mor-publish` re-runs that
export through the editor's own compiler (`mor_website_core`, so what ships
always matches your current config) and then hands transport to `rsync` over
`ssh` — delta upload, resumable, and your existing SSH keys / agent /
password prompts work untouched.

## Setup

Check this repo out **as a sibling of the editor** (it uses
`mor_website_core` as a path dependency):

```
<workspace>/mor_website_editor/                    ← the app
<workspace>/mor-website-theme-editor-ssh-publish/  ← this repo
```

```sh
cargo install --path .        # or: cargo build --release
cd /path/to/your/website      # the folder you open in the editor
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

- `rsync` and `ssh` on your machine (`pacman -S rsync` / `apt install rsync`)
- The editor repo as a sibling checkout (see Setup) — built against
  `mor_website_core` 0.1.0; rebuild this crate when you update the editor

## Ecosystem

- [MorWebsite Editor](https://github.com/MoribundInstitute) — the app this plugs into
- [mor-website-theme-editor-mcp](https://github.com/MoribundInstitute/mor-website-theme-editor-mcp) — sibling plugin: MCP engine for AI access to the editor
