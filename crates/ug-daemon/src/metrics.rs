//! The daemon's numbers in the Prometheus text format. They go over the unix
//! socket or into a file; no port is opened for them.

use std::fmt::Write;

use crate::book::{Book, Machine};

/// Upper bounds of the scan time histogram, in milliseconds.
pub const BUCKETS: [f64; 8] = [5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 1000.0, 5000.0];

fn label(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

struct Text(String);

impl Text {
    fn family(&mut self, name: &str, kind: &str, help: &str) {
        // Writing to a string cannot fail.
        let _ = writeln!(self.0, "# HELP {name} {help}\n# TYPE {name} {kind}");
    }

    fn sample(&mut self, name: &str, labels: &[(&str, &str)], value: impl std::fmt::Display) {
        let pairs: Vec<String> = labels
            .iter()
            .map(|(k, v)| format!("{k}=\"{}\"", label(v)))
            .collect();
        let set = if pairs.is_empty() {
            String::new()
        } else {
            format!("{{{}}}", pairs.join(","))
        };
        let _ = writeln!(self.0, "{name}{set} {value}");
    }

    fn one(&mut self, name: &str, kind: &str, help: &str, value: impl std::fmt::Display) {
        self.family(name, kind, help);
        self.sample(name, &[], value);
    }

    fn each<'a>(
        &mut self,
        name: &str,
        help: &str,
        machines: impl Iterator<Item = &'a Machine>,
        value: impl Fn(&Machine) -> Option<u64>,
    ) {
        self.family(name, "gauge", help);
        for machine in machines {
            if let Some(value) = value(machine) {
                self.sample(name, &[("machine", &machine.machine)], value);
            }
        }
    }
}

pub fn render(book: &Book, list_errors: u64, now_ms: u64) -> String {
    let mut text = Text(String::new());
    let totals = &book.totals;
    let present = || book.machines.values().filter(|m| m.present());

    text.family("underglass_build_info", "gauge", "The version that runs.");
    text.sample(
        "underglass_build_info",
        &[("version", env!("CARGO_PKG_VERSION"))],
        1,
    );
    text.one(
        "underglass_machines",
        "gauge",
        "Machines running here.",
        present().count(),
    );
    let families: std::collections::BTreeSet<&String> =
        present().filter_map(|m| m.family.as_ref()).collect();
    text.one(
        "underglass_families",
        "gauge",
        "Boots among those machines.",
        families.len(),
    );

    text.family(
        "underglass_scans_total",
        "counter",
        "Scans by how they ended.",
    );
    for (result, count) in [
        ("complete", totals.scans_complete),
        ("incomplete", totals.scans_incomplete),
        ("failed", totals.scans_failed),
    ] {
        text.sample("underglass_scans_total", &[("result", result)], count);
    }
    let scans = totals.scans_complete + totals.scans_incomplete + totals.scans_failed;
    text.family(
        "underglass_scan_milliseconds",
        "histogram",
        "Time one scan took.",
    );
    for (most, count) in BUCKETS.iter().zip(&totals.buckets) {
        let most = most.to_string();
        text.sample(
            "underglass_scan_milliseconds_bucket",
            &[("le", &most)],
            count,
        );
    }
    text.sample(
        "underglass_scan_milliseconds_bucket",
        &[("le", "+Inf")],
        scans,
    );
    text.sample("underglass_scan_milliseconds_sum", &[], totals.scan_millis);
    text.sample("underglass_scan_milliseconds_count", &[], scans);
    text.one(
        "underglass_read_bytes_total",
        "counter",
        "Bytes of guest memory read.",
        totals.bytes_read,
    );
    text.one(
        "underglass_findings_total",
        "counter",
        "Findings told.",
        totals.findings,
    );
    text.one(
        "underglass_notices_total",
        "counter",
        "Notices told.",
        totals.notices,
    );
    text.one(
        "underglass_list_errors_total",
        "counter",
        "Listings of the machines that failed.",
        list_errors,
    );

    text.each(
        "underglass_machine_open_findings",
        "Findings open now.",
        present(),
        |m| Some(m.ledger.open().count() as u64),
    );
    text.each(
        "underglass_machine_written_pages",
        "Pages the machine holds of its own.",
        present(),
        |m| Some(m.written_pages),
    );
    text.each(
        "underglass_machine_scan_age_seconds",
        "Since the last scan.",
        present(),
        |m| {
            m.last
                .as_ref()
                .map(|l| now_ms.saturating_sub(l.at_ms) / 1000)
        },
    );
    text.0
}
