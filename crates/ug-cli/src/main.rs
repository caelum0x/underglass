//! `underglass`: read virtax machines from outside.

mod cmd;
mod output;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Read running virtax machines from outside: nothing runs in them, they are not paused.
#[derive(Parser)]
#[command(name = "underglass", version)]
struct Arguments {
    /// A kernel profile to use before the built-in ones.
    #[arg(long, global = true, env = "UNDERGLASS_PROFILE")]
    profile: Vec<PathBuf>,
    /// Print JSON.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Every machine on this worker, with what its kernel says it is.
    List,
    /// The kernel's log of a machine, also of one that answers nothing.
    Log {
        /// A machine or a memory dump.
        target: String,
        /// Only the last records.
        #[arg(long)]
        last: Option<usize>,
    },
    /// What programs last wrote to the machine's serial console.
    Console { target: String },
    /// Where the kernel stands and what reading it cost.
    Info { target: String },
    /// A machine's memory into a sparse file, readable by its owner only.
    Dump { target: String, file: PathBuf },
    /// What scanning these forks of one point costs when they share their parent.
    Cost {
        #[arg(required = true)]
        machines: Vec<String>,
    },
    /// Kernel profiles: what Underglass knows about one exact guest kernel.
    #[command(subcommand)]
    Profile(cmd::profile::Command),
    /// `underglass NAME` runs the program `underglass-NAME` standing beside this one.
    #[command(external_subcommand)]
    Other(Vec<String>),
}

fn run(arguments: Arguments) -> cmd::Result {
    let json = arguments.json;
    let session = || ug_session::Session::new(&arguments.profile);
    match arguments.command {
        Command::List => cmd::list::run(&session()?, json),
        Command::Log { target, last } => cmd::log::run(&session()?, &target, last, json),
        Command::Console { target } => cmd::console::run(&session()?, &target, json),
        Command::Info { target } => cmd::info::run(&session()?, &target, json),
        Command::Dump { target, file } => cmd::dump::run(&session()?, &target, &file, json),
        Command::Cost { machines } => cmd::cost::run(&machines, json),
        Command::Profile(command) => cmd::profile::run(command, &arguments.profile, json),
        Command::Other(words) => cmd::external::run(&words, &arguments.profile, json),
    }
}

fn main() -> ExitCode {
    match run(Arguments::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("underglass: {}", output::printable(&error.to_string()));
            ExitCode::FAILURE
        }
    }
}
