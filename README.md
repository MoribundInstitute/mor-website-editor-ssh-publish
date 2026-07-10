# mor-website-editor-ssh-publish

SSH publisher plugin for
[**MorWebsite Editor**](https://github.com/MoribundInstitute), the Rust/Dioxus
visual editor for hand-rolled websites. One command (`mor-publish`)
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
<workspace>/mor-website-editor-ssh-publish/  ← this repo
```

```sh
cargo install --path .        # or: cargo build --release
cd /path/to/your/website      # the folder you open in the editor
mor-publish init              # writes mor-publish.toml
$EDITOR mor-publish.toml      # fill in host/user/remote_dir
```

Hostinger values live in **hPanel → Advanced → SSH Access**:

| hPanel field | `mor-publish.toml` |
|--------------|--------------------|
| **IP** | `host` (IP is fine; hostname also works) |
| **Port** | `port` (often `65002`, not 22) |
| **Username** | `user` |
| **Password** | **Do not store** — use **SSH keys → Add SSH key** |

```toml
host = "123.45.67.89"          # hPanel IP
port = 65002
user = "u123456789"
remote_dir = "domains/example.com/public_html"
identity_file = "~/.ssh/id_ed25519"   # optional but recommended
```

Copy your public key (`~/.ssh/id_ed25519.pub`) into hPanel **SSH keys → Add SSH key**
so publish works without typing a password.

## Publish

```sh
mor-publish --dry-run    # see what would upload
mor-publish              # export mor-theme.css + rsync the project up
```

Flags: `--project DIR` (run from anywhere), `--no-export` (skip the CSS
recompile), `--dry-run`. Set `delete = true` in the config to remove remote
files you've deleted locally — off by default on purpose.

### Subdomain / CMS protection (MediaWiki, WordPress, …)

By default, publish **will not** upload or delete nested app installs that
often live under `public_html` as a separate subdomain folder:

| Always skipped | How detected |
|----------------|--------------|
| `wiki/`, `mediawiki/`, `wordpress/`, `wp/`, `blog/` | Built-in name list |
| Any top-level folder with `LocalSettings.php` or `wp-config.php` | Marker scan |
| Paths in `.morignore` | Same rules as the editor project scan |
| `.git`, `node_modules`, `mor-publish.toml`, `.env` | Tooling / secrets |

Rsync excludes also protect those trees when `delete = true` (they are not
removed on the remote). To intentionally sync a protect-name folder, set
`sync_protected = true` — marker installs and `.morignore` still stay out.

Add more patterns via `exclude = ["drafts/", "staging/"]`.

## Requirements

- `rsync` and `ssh` on your machine (`pacman -S rsync` / `apt install rsync`)
- The editor repo as a sibling checkout (see Setup) — built against
  `mor_website_core` 0.1.0; rebuild this crate when you update the editor

## Ecosystem

- [MorWebsite Editor](https://github.com/MoribundInstitute) — the app this plugs into
- [mor-website-editor-mcp](https://github.com/MoribundInstitute/mor-website-editor-mcp) — sibling plugin: MCP engine for AI access to the editor
