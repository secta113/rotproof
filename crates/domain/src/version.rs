//! A version as SemVer writes and orders it, and the version of Rotproof that runs.
//!
//! A project's files are up to a version (`files` in the declaration), and the upgrade, the check of it and the
//! crossing of a version each compare two, so how a version is read and ordered is one rule here. A pre-release comes
//! before the release it leads to; build metadata and a leading `v` are not versions. The running version is here too,
//! as Cargo names it, so what reads the declaration and what upgrades it take it from one place.
//!
//! PyPI writes the same versions as PEP 440 does (`2.0.0rc3` for `2.0.0-rc.3`), in several spellings that normalize to
//! one, so a Python project's pin is read through [`pep440`] and compared as a version, never as text.

/// The version of Rotproof that runs.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A version as SemVer writes and orders it: `major.minor.patch`, then an optional pre-release after `-`
/// (`1.0.0-rc.1`, the form Cargo takes, which PyPI shows as `1.0.0rc1`). A pre-release comes before the release it
/// leads to, so a project whose files are up to `1.0.0-rc.1` is behind `1.0.0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    core: (u64, u64, u64),
    /// The identifiers of the pre-release, empty for a release
    pre: Vec<Identifier>,
}

/// One dot-separated identifier of a pre-release: digits are compared as a number and come before any other.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Identifier {
    Number(u64),
    Text(String),
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        self.core
            .cmp(&other.core)
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                // Identifier by identifier, and a shorter list that is a prefix of the other comes first, as SemVer
                // orders them
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The version `text` names, or `None` when it is not one: no `v`, no space, no build metadata (`+...`).
pub fn version(text: &str) -> Option<Version> {
    let (core, pre) = match text.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (text, None),
    };
    let mut parts = core.split('.').map(|part| {
        // A part is digits only: no sign, no space
        (!part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<u64>().ok())
            .flatten()
    });
    let core = (parts.next()??, parts.next()??, parts.next()??);
    if parts.next().is_some() {
        return None;
    }
    let pre = match pre {
        None => Vec::new(),
        Some(pre) => pre.split('.').map(identifier).collect::<Option<Vec<_>>>()?,
    };
    Some(Version { core, pre })
}

/// An identifier of a pre-release: ASCII letters, digits and `-`, not empty, and digits alone without a leading zero.
fn identifier(text: &str) -> Option<Identifier> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    if text.bytes().all(|b| b.is_ascii_digit()) {
        if text.len() > 1 && text.starts_with('0') {
            return None;
        }
        return text.parse().ok().map(Identifier::Number);
    }
    Some(Identifier::Text(text.to_string()))
}

/// What a PEP 440 version is to Rotproof's own versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pep440 {
    /// The SemVer version it normalizes to (`2.0.0rc2` is `2.0.0-rc.2`)
    Semver(Version),
    /// A version of PEP 440's that no version of Rotproof is: another epoch, a post-release, a development or local
    /// version, or a fourth number
    Other,
}

/// The pre-release words of PEP 440, longest first where one begins another, and the SemVer identifier each is.
const PRE_WORDS: [(&str, &str); 8] = [
    ("alpha", "alpha"),
    ("beta", "beta"),
    ("preview", "rc"),
    ("pre", "rc"),
    ("rc", "rc"),
    ("a", "alpha"),
    ("b", "beta"),
    ("c", "rc"),
];

/// The version `text` names as PEP 440 writes one, in any spelling it normalizes (a leading `v`, any case, `-`, `_` or
/// `.` before a pre-release, `alpha` for `a`, `c` or `preview` for `rc`, a missing number for 0, `2.0` for `2.0.0`), or
/// `None` when it is none. `Semver` when it is a release or a pre-release of three numbers (the trailing zeros of a
/// release are no number: `2.0.0.0` is `2.0.0`), so that it orders with [`version`]'s; `Other` for the rest.
pub fn pep440(text: &str) -> Option<Pep440> {
    let lower = text.trim().to_ascii_lowercase();
    let rest = lower.strip_prefix('v').unwrap_or(&lower);
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let (epoch, rest) = match rest.split_once('!') {
        Some((epoch, rest)) => (Some(epoch), rest),
        None => (None, rest),
    };
    if epoch.is_some_and(|epoch| !digits(epoch)) {
        return None;
    }
    let plain = epoch.is_none_or(|epoch| epoch.bytes().all(|b| b == b'0'));
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(rest.len());
    let (mut release, mut after) = rest.split_at(end);
    // The dot that starts `.post1` is no part of the release
    if let Some(shorter) = release.strip_suffix('.') {
        release = shorter;
        after = &rest[shorter.len()..];
    }
    let numbers = release
        .split('.')
        .map(|part| digits(part).then(|| part.parse::<u64>().ok()))
        .collect::<Option<Vec<_>>>()?;
    let mut core: Vec<u64> = Vec::new();
    for number in &numbers {
        // A number too large for 64 bits is no version of Rotproof's
        core.push(number.unwrap_or(u64::MAX));
    }
    let (pre, after) = pre_release(after);
    let suffixed = !after.is_empty();
    if suffixed {
        let tail = after.strip_prefix(['-', '_', '.']).unwrap_or(after);
        let known = after.starts_with('+')
            || tail.starts_with("post")
            || tail.starts_with("rev")
            || tail.starts_with("dev")
            || tail.starts_with(|c: char| c.is_ascii_digit())
            || tail
                .strip_prefix('r')
                .is_some_and(|n| n.is_empty() || digits(n));
        if !known {
            return None;
        }
    }
    while core.len() > 3 && core.last() == Some(&0) {
        core.pop();
    }
    if suffixed || !plain || core.len() > 3 {
        return Some(Pep440::Other);
    }
    core.resize(3, 0);
    Some(Pep440::Semver(Version {
        core: (core[0], core[1], core[2]),
        pre: pre.map_or_else(Vec::new, |(word, number)| {
            vec![
                Identifier::Text(word.to_string()),
                Identifier::Number(number),
            ]
        }),
    }))
}

/// A pre-release at the start of `text` (`rc2`, `-alpha.1`, `b`), as the SemVer identifier and the number (0 when none
/// is written), and what follows it. Nothing is taken when `text` starts with no pre-release.
fn pre_release(text: &str) -> (Option<(&'static str, u64)>, &str) {
    let at = text.strip_prefix(['-', '_', '.']).unwrap_or(text);
    for (word, identifier) in PRE_WORDS {
        let Some(after) = at.strip_prefix(word) else {
            continue;
        };
        // The number follows the word, with one separator between when it is written
        let number = after.strip_prefix(['-', '_', '.']).unwrap_or(after);
        let length = number.bytes().take_while(u8::is_ascii_digit).count();
        if length == 0 {
            return (Some((identifier, 0)), after);
        }
        return match number[..length].parse() {
            Ok(n) => (Some((identifier, n)), &number[length..]),
            Err(_) => (Some((identifier, u64::MAX)), &number[length..]),
        };
    }
    (None, text)
}

/// The spelling of a version of Rotproof's as PEP 440 and PyPI write it (`2.0.0-rc.3` is `2.0.0rc3`): the version as it
/// is when its pre-release is none of `alpha`, `beta` and `rc` with one number.
pub fn pep440_spelling(semver: &str) -> String {
    let Some((core, pre)) = semver.split_once('-') else {
        return semver.to_string();
    };
    for (word, letter) in [("alpha", "a"), ("beta", "b"), ("rc", "rc")] {
        if let Some(number) = pre.strip_prefix(word).and_then(|n| n.strip_prefix('.'))
            && !number.is_empty()
            && number.bytes().all(|b| b.is_ascii_digit())
        {
            return format!("{core}{letter}{number}");
        }
    }
    semver.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_three_numbers_and_a_pre_release() {
        for good in [
            "0.2.0",
            "10.0.12",
            "1.0.0-rc.1",
            "1.0.0-alpha",
            "1.0.0-x-y.7.z",
        ] {
            assert!(version(good).is_some(), "{good}");
        }
        for bad in [
            "0.2",
            "0.2.0.1",
            "0.2.x",
            "v0.2.0",
            " 0.2.0",
            "0..1",
            "+1.0.0",
            "1.0.0-",
            "1.0.0-rc..1",
            "1.0.0-rc.01",
            "1.0.0-rc_1",
            "1.0.0+build",
            // The form PyPI shows: the declaration takes the version as Rotproof writes it, from Cargo
            "1.0.0rc1",
        ] {
            assert_eq!(version(bad), None, "{bad}");
        }
        assert!(version("0.10.0") > version("0.9.9"));
    }

    fn semver(text: &str) -> Pep440 {
        Pep440::Semver(version(text).expect("a version"))
    }

    #[test]
    fn pep_440_in_every_spelling_that_normalizes_to_a_version_is_that_version() {
        for (python, as_semver) in [
            ("2.0.0", "2.0.0"),
            ("2.0", "2.0.0"),
            ("2", "2.0.0"),
            ("2.0.0.0", "2.0.0"),
            ("v2.0.0", "2.0.0"),
            (" 2.0.0 ", "2.0.0"),
            ("2.0.0rc3", "2.0.0-rc.3"),
            ("2.0.0RC3", "2.0.0-rc.3"),
            ("2.0.0-rc.3", "2.0.0-rc.3"),
            ("2.0.0_rc_3", "2.0.0-rc.3"),
            ("2.0.0.rc3", "2.0.0-rc.3"),
            ("2.0.0c3", "2.0.0-rc.3"),
            ("2.0.0pre3", "2.0.0-rc.3"),
            ("2.0.0preview3", "2.0.0-rc.3"),
            ("2.0rc3", "2.0.0-rc.3"),
            ("2.0.0rc", "2.0.0-rc.0"),
            ("2.0.0a1", "2.0.0-alpha.1"),
            ("2.0.0alpha1", "2.0.0-alpha.1"),
            ("2.0.0-alpha.1", "2.0.0-alpha.1"),
            ("2.0.0b2", "2.0.0-beta.2"),
            ("2.0.0beta.2", "2.0.0-beta.2"),
            ("0!2.0.0rc3", "2.0.0-rc.3"),
        ] {
            assert_eq!(pep440(python), Some(semver(as_semver)), "{python}");
        }
        // Ordered as SemVer orders them: by the version, never by the text
        let read = |text: &str| match pep440(text) {
            Some(Pep440::Semver(version)) => version,
            other => panic!("{text}: {other:?}"),
        };
        assert!(read("2.0.0rc10") > read("2.0.0rc3"));
        assert!(read("2.0.0rc3") < read("2.0.0"));
        assert!(read("2.0.0a9") < read("2.0.0b1"));
        assert!(read("2.0.0b9") < read("2.0.0rc1"));
    }

    #[test]
    fn a_version_of_pep_440_that_no_semver_is_is_other_and_a_text_that_is_none_is_none() {
        for other in [
            "2.0.0.post1",
            "2.0.0-1",
            "2.0.0post1",
            "2.0.0.rev1",
            "2.0.0.r1",
            "2.0.0rc3.post1",
            "2.0.0rc3.dev1",
            "2.0.0.dev1",
            "2.0.0rc3+local.1",
            "1!2.0.0",
            "2.0.0.1",
            "2.0.0.0.1",
        ] {
            assert_eq!(pep440(other), Some(Pep440::Other), "{other}");
        }
        for none in [
            "",
            " ",
            "v",
            "latest",
            "x",
            "2.x",
            "2.*",
            "2..0",
            ".2",
            "^2.0.0",
            ">=2",
            "2.0.0,<3",
            "2.0.0 3",
            "a1",
            "2.0.0rcx",
            "!2.0",
            "x!2.0",
            "2.0.0;",
            "2.0.0 || 3",
        ] {
            assert_eq!(pep440(none), None, "{none:?}");
        }
    }

    #[test]
    fn a_version_of_rotproofs_is_written_for_pypi_as_pep_440_writes_it() {
        for (semver, python) in [
            ("2.0.0", "2.0.0"),
            ("2.0.0-rc.3", "2.0.0rc3"),
            ("1.0.0-alpha.1", "1.0.0a1"),
            ("1.0.0-beta.12", "1.0.0b12"),
            ("1.0.0-rc.10", "1.0.0rc10"),
            // What PEP 440 has no spelling of is kept
            ("1.0.0-x.1", "1.0.0-x.1"),
            ("1.0.0-rc", "1.0.0-rc"),
            ("1.0.0-rc.1.2", "1.0.0-rc.1.2"),
        ] {
            assert_eq!(pep440_spelling(semver), python, "{semver}");
        }
        // Read back, it is the version it was
        for semver in ["2.0.0", "2.0.0-rc.3", "1.0.0-alpha.1", "1.0.0-beta.12"] {
            assert_eq!(
                pep440(&pep440_spelling(semver)),
                Some(self::semver(semver)),
                "{semver}"
            );
        }
    }

    #[test]
    fn a_pre_release_comes_before_its_release_in_semver_order() {
        // SemVer 2.0.0, section 11, with the release Rotproof is going to
        let ordered = [
            "0.4.0",
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0-rc.2",
            "1.0.0-rc.10",
            "1.0.0",
            "1.0.1-rc.1",
        ];
        for pair in ordered.windows(2) {
            assert!(version(pair[0]) < version(pair[1]), "{pair:?}");
        }
        assert_eq!(version("1.0.0-rc.1"), version("1.0.0-rc.1"));
    }
}
