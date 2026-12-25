//! `underglass`: read virtax machines from outside.

mod checks;
mod cmd;
mod exit;
mod output;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{CommandFactory, Parser, Subcommand};

/// Read running virtax machines from outside: nothing runs in them, they are not paused.
#[derive(Parser)]
#[command(name = "underglass", version, after_help = exit::TABLE)]
struct Arguments {
    /// A kernel profile to use before the built-in ones.
    #[arg(long, global = true, env = "UNDERGLASS_PROFILE")]
    profile: Vec<PathBuf>,
    /// Print JSON.
    #[arg(long, global = true)]
    json: bool,
    /// The configuration file [default: /etc/underglass/config.toml, where there is one].
    #[arg(long, global = true, env = "UNDERGLASS_CONFIG")]
    config: Option<PathBuf>,
    /// The daemon's socket, in place of the configured one.
    #[arg(long, global = true, env = "UNDERGLASS_SOCKET")]
    socket: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Follow every machine of this worker and report each finding once.
    Daemon,
    /// The whole fleet as the daemon sees it, redrawn.
    Top(cmd::top::Arguments),
    /// Look at machines or dumps now; exits 1 on a finding, 4 if not all was checked.
    Scan(cmd::scan::Arguments),
    /// What the daemon knows of one machine.
    Show { machine: String },
    /// Follow what the daemon finds, clears and sees go.
    Watch(cmd::watch::Arguments),
    /// Print the commands that would put a machine aside. None of them is run.
    Quarantine { machine: String },
    /// The daemon's numbers in the Prometheus text format.
    Metrics,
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
    /// Check or print the configuration.
    #[command(subcommand)]
    Config(cmd::config::Command),
    /// Put the program, its service, completions and manual pages in place and start it.
    Install(cmd::install::Arguments),
    /// Take away what `install` put there, and nothing else.
    Uninstall(cmd::install::Removal),
    /// Lock this process down as the daemon is and try what must not work.
    Sandbox,
    /// Print the script that teaches a shell to complete underglass.
    Completions { shell: clap_complete::Shell },
    /// The manual page, or all of them into a folder.
    Man {
        /// Write one page for each command here.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// `underglass NAME` runs the program `underglass-NAME` standing beside this one.
    #[command(external_subcommand)]
    Other(Vec<String>),
}

fn run(arguments: Arguments) -> cmd::Result {
    let Arguments {
        profile,
        json,
        config,
        socket,
        command,
    } = arguments;
    let session = || ug_session::Session::new(&profile);
    let context = cmd::Context {
        profiles: &profile,
        config: config.as_deref(),
        socket: socket.as_deref(),
        json,
    };
    match command {
        Command::Daemon => cmd::daemon::run(&context),
        Command::Top(arguments) => cmd::top::run(&context, &arguments),
        Command::Scan(arguments) => cmd::scan::run(&context, &arguments),
        Command::Show { machine } => cmd::show::run(&context, &machine),
        Command::Watch(arguments) => cmd::watch::run(&context, &arguments),
        Command::Quarantine { machine } => cmd::quarantine::run(&context, &machine),
        Command::Metrics => cmd::metrics::run(&context),
        Command::List => cmd::list::run(&session()?, json),
        Command::Log { target, last } => cmd::log::run(&session()?, &target, last, json),
        Command::Console { target } => cmd::console::run(&session()?, &target, json),
        Command::Info { target } => cmd::info::run(&session()?, &target, json),
        Command::Dump { target, file } => cmd::dump::run(&session()?, &target, &file, json),
        Command::Cost { machines } => cmd::cost::run(&machines, json),
        Command::Profile(command) => cmd::profile::run(command, &profile, json),
        Command::Config(command) => cmd::config::run(&context, &command),
        Command::Install(arguments) => {
            cmd::install::install(&context, &arguments, &Arguments::command())
        }
        Command::Uninstall(arguments) => cmd::install::uninstall(&context, &arguments),
        Command::Sandbox => cmd::sandbox::run(&context),
        Command::Completions { shell } => {
            cmd::shell::completions(shell, &Arguments::command(), json)
        }
        Command::Man { out } => cmd::shell::man(out.as_deref(), &Arguments::command(), json),
        Command::Other(words) => cmd::external::run(&words, &profile, json),
    }
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    let json = arguments.json;
    match run(arguments) {
        Ok(exit) => exit.code(),
        Err(error) => {
            let message = error.to_string();
            if json {
                // The exit code says it too, if this cannot be written.
                let _ = output::json(&serde_json::json!({ "error": message }));
            } else {
                eprintln!("underglass: {}", output::printable(&message));
            }
            ExitCode::from(exit::FAILED)
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    #[test]
    fn the_command_tree_is_sound() {
        super::Arguments::command().debug_assert();
    }
}
