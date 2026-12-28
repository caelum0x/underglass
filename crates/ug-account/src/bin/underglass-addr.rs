//! `underglass addr <machine> <address>…`: what stands there.

use std::process::ExitCode;

use clap::Parser;
use ug_account::address::Reader;
use ug_objects::cli::{Common, Result, heading, json, line, main as run_command};

/// What stands at an address of a machine's kernel: a function, a field of one
/// process's structure, a byte of a cached file, a place on a stack.
#[derive(Parser)]
#[command(name = "underglass addr")]
struct Arguments {
    #[command(flatten)]
    common: Common,
    /// `0xffff…`, `phys:0x…`, a symbol, or `symbol+0x10`.
    #[arg(required = true)]
    addresses: Vec<String>,
    /// Also name what the next N words from there point to.
    #[arg(long, default_value_t = 0)]
    words: u64,
}

fn run(arguments: &Arguments) -> Result<u8> {
    let (kernel, _) = arguments.common.open()?;
    let reader = Reader::new(&kernel)?;
    let mut found = Vec::new();
    for text in &arguments.addresses {
        found.push(reader.parse(text)?);
    }
    if arguments.common.json {
        json(&found)?;
        return Ok(0);
    }
    for at in &found {
        line(&format!("{:#x}  {}", at.address, at.what))?;
        for more in &at.more {
            line(&format!("    {more}"))?;
        }
        if arguments.words > 0 {
            heading("    the words from there")?;
            for (address, value, named) in reader.words(at.address, arguments.words.min(512)) {
                let named = named.unwrap_or_else(|| reader.text_of(value));
                line(&format!("    {address:#x}  {value:016x}  {named}"))?;
            }
        }
    }
    Ok(0)
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    run_command("addr", || run(&arguments))
}
