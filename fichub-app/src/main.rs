use clap::{Parser, Subcommand};
mod config;
mod commands;
mod gui;
mod logger;

#[derive(Parser, Debug)]
#[command(name = "fichub-custodian", version, about = "Manage your Fanfiction Library with FicHub", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Option<CustodianSubcommand>,
}

#[derive(Subcommand, Debug)]
enum CustodianSubcommand {
    /// Access the command line interface tools
    Cli {
        #[command(subcommand)]
        action: CliAction,
    },
}

#[derive(Subcommand, Debug)]
pub enum CliAction {
    /// Download a fanfiction directly from Fichub (Parity with old fichub-cli)
    Get {
        #[arg(short, long, help = "The url of the fanfiction enclosed within quotes")]
        url: Option<String>,
        
        #[arg(short, long, help = "Path to a file to read URLs from")]
        infile: Option<String>,

        #[arg(short, long, help = "Enter a comma separated list of urls to download")]
        list_url: Option<String>,

        #[arg(short = 'o', long, help = "Path to the Output directory for files (default: Current Directory)")]
        out_dir: Option<String>,

        #[arg(long, help = "Download Formats, comma separated if multiple: epub (default), mobi, pdf or html")]
        format: Option<String>,
        
        #[arg(long, help = "Force overwrite of an existing file")]
        force: bool,
    },
    
    /// Sync your physical library with the database (imports new files, updates moved files)
    Reindex {
        #[arg(help = "The exact canonical root folder of your physical library")]
        folder: String,

        #[arg(long, help = "Optional path to a legacy fichub-cli-metadata sqlite database to import from")]
        legacy_db: Option<String>,
    },
    
    /// Check your tracked SQLite fics for updates on FicHub (Metadata only)
    Fetch {
        #[arg(short, long, help = "Force API check even if checked today")]
        force: bool,
    },
    
    /// Pull updates for tracked fics (Downloads if stale)
    Pull {
        #[arg(short, long, help = "Force download even if not identified as stale")]
        force: bool,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command {
        Some(CustodianSubcommand::Cli { action }) => {
            logger::init(None);
            match action {
                CliAction::Get { url, infile, list_url, out_dir, format: _, force: _ } => {
                    commands::get::run_get(url, infile, list_url, out_dir).await?;
                }
                CliAction::Reindex { folder, legacy_db } => {
                    commands::reindex::run_reindex(folder, legacy_db).await?;
                }
                CliAction::Fetch { force } => {
                    commands::fetch::run_fetch(force).await?;
                }
                CliAction::Pull { force } => {
                    commands::pull::run_pull(force).await?;
                }
            }
        }
        None => {
            // Default Graphic User Interface Route
            gui::launch();
        }
    }
    
    Ok(())
}
