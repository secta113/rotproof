//! Entry points from outside: the command line. Each turns what comes in into a call of an input port in
//! `protocol.inbound`, and knows nothing else of the project: neither the use cases nor `domain`.
//!
//! May import `protocol.inbound`.

pub mod cli;
mod help;
mod lines;
mod out;
mod sizes;

/// A count and what it counts, `one` when it is 1 and `many` otherwise: `1 entry`, `2 entries`.
fn counted(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_takes_the_singular_for_one_and_the_plural_for_any_other() {
        assert_eq!(counted(1, "entry", "entries"), "1 entry");
        assert_eq!(counted(0, "entry", "entries"), "0 entries");
        assert_eq!(counted(2, "entry", "entries"), "2 entries");
    }
}
