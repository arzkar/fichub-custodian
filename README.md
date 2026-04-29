# FicHub Custodian

FicHub Custodian is a comprehensive tool designed to help you manage your Fanfiction Library with [FicHub](https://fichub.net/). It offers both a fully-featured Command Line Interface (CLI) and a Graphical User Interface (GUI) powered by Tauri.

## Features

FicHub Custodian provides tools to download fanfics, manage your downloaded library, and keep everything up-to-date.

* **GUI:** Launch the application without arguments for a graphical interface to manage your library.
* **CLI:** Use the `cli` subcommand for headless operations and scripting.
  * **Get:** Download fanfiction directly from FicHub by URL, a list of URLs, or an input file.
  * **Reindex:** Sync your physical library folder with the local database, and optionally migrate from a legacy `fichub-cli-metadata` database.
  * **Fetch:** Check your tracked database for metadata updates from FicHub.
  * **Pull:** Download updates for any fics in your library that have been identified as stale.

## Project Structure

This is a Rust workspace consisting of the following crates:

- `fichub-app` / `fichub-custodian`: The main application crate, providing both the CLI and the Tauri GUI.
- `fichub-core`: Handles core logic and network requests to the FicHub API.
- `fichub-metadata`: Manages the local SQLite database, EPUB metadata extraction, and library indexing.

## Build Instructions

Ensure you have [Rust](https://www.rust-lang.org/tools/install) installed, as well as the necessary dependencies for building Tauri applications.

To build the release binary:

```bash
cargo build --release
```

To run the application GUI in development mode:

```bash
cargo tauri dev
```

## CLI Usage

When using the CLI, invoke the tool with the `cli` subcommand followed by the action:

```bash
# Example: Download a specific fanfiction
fichub-custodian cli get --url "https://archiveofourown.org/works/..."
```

### Available CLI Actions

* `get`: Download a fanfiction directly from Fichub (parity with the old `fichub-cli`).
* `reindex`: Sync your physical library with the database (imports new files, updates moved files).
* `fetch`: Check your tracked SQLite fics for updates on FicHub (metadata only).
* `pull`: Pull updates for tracked fics (downloads if stale).

Use `fichub-custodian cli <action> --help` for more details on specific options for each action.

## License

This project is licensed under the GNU Affero General Public License v3.0 (AGPL-3.0) - see the [LICENSE](LICENSE) file for details.
