//! A wrong name or number here would ask the module about another machine.

use ug_abi::{Failure, HOLDS, Name, READ, REGIONS};

#[test]
fn request_numbers_are_those_the_kill_test_used_on_a_real_module() {
    // killers/k1.py computes them the same way and answered on virtax 0.1.20.
    assert_eq!(
        REGIONS,
        (3 << 30) | (40 << 16) | (u32::from(b'x') << 8) | 16
    );
    assert_eq!(HOLDS, (3 << 30) | (96 << 16) | (u32::from(b'x') << 8) | 8);
    assert_eq!(READ, (3 << 30) | (120 << 16) | (u32::from(b'x') << 8) | 14);
}

#[test]
fn a_name_keeps_its_closing_zero_and_a_failure_is_not_lost() {
    let long = "a".repeat(63);
    assert_eq!(Name::new(&long).unwrap().text(), long);
    assert!(Name::new(&"a".repeat(64)).is_err());
    assert!(Name::new("a\0b").is_err());
    assert!(Name::new("").is_err());
    assert_eq!(Failure::from_code(0), None);
    assert_eq!(Failure::from_code(2), Some(Failure::NoSuchRegion));
}
