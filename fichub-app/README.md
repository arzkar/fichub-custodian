# Fichub Custodian CLI

The `fichub-custodian` interface is a high-performance command-line companion to the Fichub Custodian GUI. It is designed to manage large ebook libraries with precision, offering unified synchronization, rich metadata extraction, and intelligent API throttling.

---

## 🚀 Getting Started

The CLI is bundled within the main `fichub-custodian` binary. To access the terminal-based toolset, use the `cli` subcommand.

```bash
fichub-custodian cli [COMMAND] [OPTIONS]
```

### Core Workflow
1. **Initialize**: Use `reindex` to scan your existing library.
2. **Synchronize**: Use `fetch` to identify updates on the FicHub servers.
3. **Upgrade**: Use `pull` to download and replace stale ebooks.

---

## 📖 Command Reference

### 1. Library Synchronization (`reindex`)
Synchronizes your physical folder with the local database. This command is non-destructive and performs the following:
- **New File Discovery**: Identifies `.epub` files not yet in your database, extracts their metadata, and imports them.
- **Relocation Tracking**: Updates the database if files have been moved or renamed.
- **Rich Imports**: If a file is recognized as a FicHub export, the CLI fetches full metadata (Favs, Follows, Reviews) from the API.

**Usage:**
```bash
fichub-custodian cli reindex /absolute/path/to/library
```

### 2. Metadata Refresh (`fetch`)
Hits the FicHub API for every fanfiction in your library to check for new chapters or remote changes.
- **Lightweight**: This only updates metadata and does not download files.
- **Intelligent Tracking**: Updates the "Latest" tracking fields in your library, which highlights fics as "Stale" in the GUI.

**Options:**
- `-f, --force`: Overrides the daily check-frequency safeguard and hits the API anyway.

**Usage:**
```bash
fichub-custodian cli fetch
```

### 3. Bulk Updates (`pull`)
Downloads the latest versions of any fanfictions identified as "Stale" (remote version newer than local version).
- **Automated**: Replaces the old file with the new one and updates the local metadata (chapter count, word count, file hash).
- **Safe**: Resets tracking fields only after a successful download and hash verification.

**Options:**
- `-f, --force`: Forces a redownload of all tracked fanfictions, even if they aren't marked as stale.

**Usage:**
```bash
fichub-custodian cli pull
```

### 4. Legacy Download Parity (`get`)
Provides the same functionality as the classic `fichub-cli`. Useful for downloading new stories directly into your managed library.

**Options:**
- `-u, --url <URL>`: Direct download from a single URL.
- `-i, --infile <PATH>`: Batch download from a text file containing URLs.
- `-l, --list-url <URLS>`: Comma-separated list of URLs.
- `-o, --out-dir <PATH>`: Override the download directory.
- `--format <EXT>`: Selection of `epub`, `mobi`, `pdf`, or `html`.

**Usage:**
```bash
fichub-custodian cli get --url "https://fanfiction.net/s/..."
```

---

## ⚙️ Configuration

`fichub-custodian` respects a global configuration file located in your system's standard data directories:

- **macOS**: `~/Library/Application Support/fichub/fichub_cli/config.json`
- **Linux**: `~/.local/share/fichub/fichub_cli/config.json`
- **Windows**: `%AppData%\fichub\fichub_cli\config.json`

### Filename Templates
You can customize how files are saved using placeholders. Common placeholders include:
- `[title]`: Story name
- `[author]`: Author name
- `[fandom]`: Primary fandom (used for folder organization)
- `[chapters]`: Current chapter count

---

## 🛡️ API Throttling & Safeguards

To prevent accidental load on the FicHub servers, the CLI implements a **Daily Synchronization Guard**:
- If a fanfiction has already been checked via the API within the last 24 hours, the CLI will skip it during `fetch` or `pull` operations.
- The system will prompt you interactively if you wish to bypass this safeguard:
  `! 5 fics were already checked today. Skip them? [Y=Skip, n=Force All, c=Cancel]`

---

## 🛠️ Architecture

`fichub-custodian` is built on a modular Rust architecture:
- **fichub-metadata**: Rust wrapper for the SQLite library management layer.
- **fichub-core**: High-speed asynchronous HTTP client for the FicHub API.
- **fichub-gui**: Cross-platform desktop interface built with Tauri.
