//! Loaded modules. A module is on a list, has an object in `/sys/module`,
//! stands in the tree that finds code by address, and above all has code that a
//! processor can execute. It can be taken out of the first three and still run;
//! it cannot run without the page tables saying that its code is code.

mod areas;
mod hidden;
mod lists;
mod owners;
mod pages;

use serde::Serialize;
use ug_kernel::{Kernel, KernelError, Module};

use crate::steady::steady;

pub use areas::{Code, Stretch, code};
pub use hidden::{HiddenModule, UnownedCode};
pub use lists::all_memory;
pub use owners::{Claim, packs};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModuleView {
    /// The `modules` list, what `/proc/modules` shows.
    List,
    /// The objects under `/sys/module`.
    Kset,
    /// Modules whose code the page tables have as executable.
    ExecutableAreas,
}

impl ModuleView {
    pub const ALL: [ModuleView; 3] = [
        ModuleView::List,
        ModuleView::Kset,
        ModuleView::ExecutableAreas,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ModuleView::List => "module-list",
            ModuleView::Kset => "kset",
            ModuleView::ExecutableAreas => "executable-areas",
        }
    }
}

/// The modules one view shows, by the address of their code. A module that is
/// still loading or already going is left out: no view must hold those.
pub fn modules(kernel: &Kernel, view: ModuleView) -> Result<Vec<Module>, KernelError> {
    let mut found: Vec<Module> = steady(kernel, || {
        let addresses = match view {
            ModuleView::List => lists::list(kernel)?,
            ModuleView::Kset => lists::kset(kernel)?,
            ModuleView::ExecutableAreas => areas::modules(kernel)?,
        };
        Ok(addresses
            .into_iter()
            .filter_map(|address| lists::read(kernel, address).ok())
            .filter(|found| found.live)
            .map(|found| found.module)
            .collect())
    })?;
    found.sort_by_key(|m| (m.text, m.address));
    found.dedup_by_key(|m| m.address);
    Ok(found)
}
