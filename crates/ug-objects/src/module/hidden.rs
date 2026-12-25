//! A module that one place names and another does not, and code that none
//! names at all.

use std::collections::BTreeSet;

use ug_kernel::{Check, Finding, Kernel, KernelError, Kind};

use crate::steady::steady;

use super::{areas, lists};

pub struct HiddenModule;
pub struct UnownedCode;

impl Check for HiddenModule {
    fn name(&self) -> &'static str {
        "hidden-module"
    }

    fn run(&self, kernel: &Kernel) -> Result<Vec<Finding>, KernelError> {
        steady(kernel, || {
            let code = areas::code(kernel)?;
            let views: [(&str, BTreeSet<u64>); 3] = [
                ("module-list", lists::list(kernel)?.into_iter().collect()),
                ("kset", lists::kset(kernel)?.into_iter().collect()),
                ("module-tree", lists::tree(kernel)?.into_iter().collect()),
            ];
            let mut everywhere: BTreeSet<u64> = code.modules.iter().copied().collect();
            everywhere.extend(views.iter().flat_map(|(_, found)| found));
            let mut findings = Vec::new();
            for address in everywhere {
                let Ok(found) = lists::read(kernel, address) else {
                    continue;
                };
                let missing: Vec<&str> = views
                    .iter()
                    .filter(|(_, found)| !found.contains(&address))
                    .map(|(name, _)| *name)
                    .collect();
                if !found.live || missing.is_empty() {
                    continue;
                }
                let module = found.module;
                let mut seen: Vec<&str> = views
                    .iter()
                    .filter(|(_, found)| found.contains(&address))
                    .map(|(name, _)| *name)
                    .collect();
                if code.modules.contains(&address) {
                    seen.push("executable-areas");
                }
                let mut finding = Finding::new(
                    Kind::HiddenModule,
                    format!("{} at {address:#x}", module.name),
                    format!(
                        "module {} has {} bytes of code at {:#x} and is missing from {}: it took itself out",
                        module.name,
                        module.text_size,
                        module.text,
                        missing.join(" and "),
                    ),
                );
                finding.address = Some(module.text);
                finding.seen_in = seen.into_iter().map(str::to_owned).collect();
                finding.missing_from = missing.into_iter().map(str::to_owned).collect();
                findings.push(finding);
            }
            Ok(findings)
        })
    }
}

impl Check for UnownedCode {
    fn name(&self) -> &'static str {
        "unowned-code"
    }

    fn run(&self, kernel: &Kernel) -> Result<Vec<Finding>, KernelError> {
        let code = steady(kernel, || areas::code(kernel))?;
        Ok(code
            .unowned
            .iter()
            // With a module behind it, it is the hidden module's finding.
            .filter(|s| !s.in_bpf_pack && s.module.is_none())
            .map(|s| {
                let mut finding = Finding::new(
                    Kind::UnownedCode,
                    format!("code at {:#x}", s.start),
                    format!(
                        "{} bytes of executable memory at {:#x} belong to no module, BPF program or probe",
                        s.length, s.start,
                    ),
                );
                finding.address = Some(s.start);
                finding.seen_in = vec!["page-tables".into()];
                finding.missing_from = ["modules", "bpf", "probes"].map(str::to_owned).into();
                finding
            })
            .collect())
    }
}
