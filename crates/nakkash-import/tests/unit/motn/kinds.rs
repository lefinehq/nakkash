use std::collections::HashSet;

use super::*;

/// A kind is known by its code, whatever language its name is in.
#[test]
fn a_kind_is_known_by_its_code() {
    let code = "A1A40F72A21111D7A40E00039366FB58";
    assert_eq!(kind(code, "Einblenden/Ausblenden"), Kind::Fade);
    assert_eq!(kind("0", "Neues"), Kind::Other("Neues".to_owned()));
}

#[test]
fn no_code_is_in_the_table_twice() {
    let codes: HashSet<&str> = KINDS.iter().map(|(code, _)| *code).collect();
    assert_eq!(codes.len(), KINDS.len());
}
