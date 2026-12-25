//! `underglass lsmod`: the modules of a machine by every view, and the account
//! of its executable memory.

use std::collections::BTreeMap;
use std::process::ExitCode;

use clap::Parser;
use serde::Serialize;
use ug_kernel::Module;
use ug_objects::cli::{self, Common, Result};
use ug_objects::module::{self, Code, ModuleView};

/// The modules of a machine, read from outside.
#[derive(Parser)]
#[command(name = "underglass lsmod")]
struct Arguments {
    #[command(flatten)]
    common: Common,
}

#[derive(Serialize)]
struct Row {
    #[serde(flatten)]
    module: Module,
    seen_in: Vec<&'static str>,
}

#[derive(Serialize)]
struct Listing {
    modules: Vec<Row>,
    code: Code,
}

fn run(arguments: Arguments) -> Result<u8> {
    let (kernel, _) = arguments.common.open()?;
    let mut found: BTreeMap<u64, Row> = BTreeMap::new();
    for view in ModuleView::ALL {
        for module in module::modules(&kernel, view)? {
            let row = found.entry(module.address).or_insert(Row {
                module,
                seen_in: Vec::new(),
            });
            row.seen_in.push(view.name());
        }
    }
    let listing = Listing {
        modules: found.into_values().collect(),
        code: module::code(&kernel)?,
    };
    if arguments.common.json {
        cli::json(&listing)?;
        return Ok(0);
    }
    let rows: Vec<Vec<String>> = listing
        .modules
        .iter()
        .map(|r| {
            vec![
                r.module.name.clone(),
                r.module.text_size.to_string(),
                format!("{:#x}", r.module.text),
                r.seen_in.join(", "),
            ]
        })
        .collect();
    cli::table(&["MODULE", "CODE", "AT", "SEEN IN"], &rows)?;
    let code = &listing.code;
    let packed: u64 = code
        .unowned
        .iter()
        .filter(|s| s.in_bpf_pack)
        .map(|s| s.bytes)
        .sum();
    let foreign: Vec<_> = code.unowned.iter().filter(|s| !s.in_bpf_pack).collect();
    cli::line("")?;
    cli::line(&format!(
        "{} bytes mapped as code after boot; {packed} bytes of filters in BPF packs; {} stretches without an owner",
        code.executable,
        foreign.len(),
    ))?;
    for s in foreign {
        cli::line(&format!("  {:#x}  {} bytes", s.start, s.length))?;
    }
    Ok(0)
}

fn main() -> ExitCode {
    cli::main("lsmod", || run(Arguments::parse()))
}
