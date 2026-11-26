use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about = "Tools for working with job logs")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Move pending (commented-out) work into a new entry for today
    TidyUp {
        /// path to the log file to tidy up
        path: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    let result = match cli.command {
        Command::TidyUp { path } => std::path::absolute(&path)
            .map_err(joblog_tools::tidy_up::Error::from)
            .and_then(|path| joblog_tools::tidy_up::tidy_up_log(&path)),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
