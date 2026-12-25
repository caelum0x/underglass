//! What an operator would run against a machine with a finding. Underglass only
//! says it: it holds no key to the API and changes no machine.

/// Commands in the order that keeps the evidence.
pub fn commands(machine: &str) -> Vec<String> {
    let short: String = machine
        .trim_start_matches("mch_")
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(12)
        .collect::<String>()
        .to_ascii_lowercase();
    // Only an id the API made goes into a command line a person may paste.
    let safe = !machine.is_empty()
        && machine
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !safe {
        return Vec::new();
    }
    vec![
        format!("vx machine capture {machine} --name evidence-{short}"),
        format!("vx machine egress {machine} eth0 --none"),
        format!("vx machine update {machine} --label underglass=quarantine"),
        format!("vx machine pause {machine}"),
    ]
}
