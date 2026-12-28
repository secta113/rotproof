//! `rotproof check`: every rule of the structure and the records, run against one repository. Each rule is judged in
//! the module of `domain` that holds it: this use case reads what it needs, runs it, and puts what it found under its
//! heading, in the order the headings are printed, with where the page on the layers says the rule (`domain::in_full`).
//!
//! What an approval or the baseline can keep is gathered from every part of the project before any of it is sorted, as
//! both are files the repository has once. The help of `rotproof check` lists the rules for a person (`CHECK_HELP` in
//! `help.rs`).
//!
//! The rules: "What `rotproof check` checks", "The order of the findings, and the warnings" and "Parts" in
//! SPECIFICATION.md.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io;

use crate::approvals::{Approvals, LayerChecks};
use crate::baseline::Frozen;
use crate::copies::Copies;
use crate::dependencies::Checked;
use crate::finding::{under, warn};
use crate::markers::Comments;
use crate::tree::{exactly, per_view, read_exact};
use domain::approvals::{self, over_limit, shown_all, sort, stale};
use domain::baseline;
use domain::declaration::Declared;
use domain::dependencies::Listing;
use domain::forbidden::{Forbidden, Rule};
use domain::guide::GUIDE;
use domain::in_full::{Said, in_full};
use domain::map::MAP_HEADING;
use domain::markers::{KNOWLEDGE_HEADING, MARKERS, Markers};
use domain::moving::Candidates;
use domain::outside::{
    UNREAD_HEADING, UNSEEN_HEADING, said_in_check, unread_findings, unseen_findings,
};
use domain::running::{PATH as RUNNING_PATH, RUNNING};
use domain::schema::Time;
use domain::suppressions::WEAKENS_HEADING;
use domain::upgrade::guide_command;
use domain::version::VERSION;
use protocol::inbound::{
    Finding, LinkedTodo, Moving, MovingFile, PartLines, Report, Sizes, Templates, TestFiles,
    Warning,
};
use protocol::outbound::Parsers;
use protocol::outbound::Tree;

/// Every broken rule in the repository `tree` holds, at `now`. An error is a file that could not be read at all.
pub fn check(tree: &dyn Tree, parsers: &dyn Parsers, now: Time) -> io::Result<Report> {
    let mut structure = crate::structure::problems(tree)?;
    let mut report = Report {
        skipped: structure.skipped,
        tests: structure.tests,
        ..Report::default()
    };
    // The lines of the page on the layers that a finding names, while the page is the one this version writes
    let page = structure
        .declared
        .as_ref()
        .and_then(domain::guide::layers_page_of)
        .filter(|page| read_exact(tree, domain::guide::LAYERS).as_ref() == Some(page));
    let page = page.as_deref();
    broken(
        &mut report,
        page,
        "the tree matches .config/rotproof.toml",
        &[Said::Structure],
        structure.found,
    );
    report.findings.extend(under(
        "every link in the tree is followed (a link is read as what it leads to; one that leads to nothing, to itself or \
         to a directory it is in, is read by no check: take it out, or make it lead to what it should)",
        crate::tree::unfollowed(tree)?,
    ));
    report.findings.extend(under(
        domain::written::HEADING,
        crate::written::links_out(tree, structure.declared.as_ref()),
    ));
    let part_tests = std::mem::take(&mut structure.part_tests);
    let mut weakened = Vec::new();
    if let Some(declared) = &structure.declared {
        report.layers_checked = declared.has_layers();
        weakened = code(tree, parsers, declared, page, part_tests, &mut report)?;
        report.findings.extend(rotproof_files(tree, declared));
    }
    let mut stale_map = Vec::new();
    if let Some(declared) = &structure.declared {
        let maps = declared
            .views()
            .into_iter()
            .flat_map(|view| said(view, crate::project::map_problems(tree, view)))
            .collect::<Vec<_>>();
        stale_map = warn(MAP_HEADING, maps).collect();
    }
    let records = crate::records::problems(tree, parsers, structure.areas, now)?;
    report.findings.extend(records.found);
    // The warnings are printed in this order: the documents that are due, then the comments of the code
    report.warnings.extend(records.warnings);
    report.warnings.extend(weakened);
    report.warnings.extend(stale_map);
    Ok(report)
}

/// Put each of `details` into `report` as a finding printed under `check`, and, when there is one, where `page` says
/// the rules `said`. `page` is the page on the layers, or `None` when the project's is not the one this version writes.
fn broken(
    report: &mut Report,
    page: Option<&str>,
    check: impl Into<Cow<'static, str>>,
    said: &[Said],
    details: impl IntoIterator<Item = String>,
) {
    let check = check.into();
    let before = report.findings.len();
    report.findings.extend(under(check.clone(), details));
    if report.findings.len() > before
        && let Some(page) = page
    {
        report
            .in_full
            .insert(check.into_owned(), in_full(page, said));
    }
}

/// The rules an import the layers may not make breaks: the table, how the layers meet, that no code imports an entry
/// file, and, where the project has them, what the units and the parts may import of each other.
fn rules_of_imports(declared: &Declared) -> Vec<Said> {
    let mut said = vec![Said::Table, Said::Ports, Said::Entry];
    if declared.is_parted() {
        said.push(Said::Parts);
    }
    if declared
        .views()
        .iter()
        .any(|view| !view.declaration.units.is_empty())
    {
        said.push(Said::Units);
    }
    said
}

/// What each check read of one part of the project (the project itself, when it declares none).
struct Run {
    layers: LayerChecks,
    manifests: Checked,
    locked: Vec<String>,
    comments: Comments,
    environment: Vec<String>,
    sizes: Sizes,
}

/// `lines`, which a check found in the part `view` is of, each starting with the part's name: unchanged for a project
/// that declares no part.
fn said(view: &Declared, lines: impl IntoIterator<Item = String>) -> impl Iterator<Item = String> {
    let part = view.said_of();
    lines.into_iter().map(move |line| format!("{part}{line}"))
}

/// The lines `rotproof check` says of the code of one part on every run, with the tests its structure check counted.
fn part_lines(run: &mut Run, tests: Option<TestFiles>, part: String) -> PartLines {
    PartLines {
        part,
        moving: run.layers.direction.moving.take().map(moving),
        outside: said_in_check(&run.layers.direction.outside),
        templates: run
            .layers
            .direction
            .templates
            .take()
            .map(|premise| Templates {
                read_as: premise.read_as,
                not_judged: premise.not_judged,
            }),
        tests,
        sizes: Some(std::mem::take(&mut run.sizes)),
        io_net: run.layers.io.excluded.line(),
    }
}

/// What to say of the code that is moving, from the order to move it in.
fn moving(order: domain::moving::Order) -> Moving {
    Moving {
        total: order.total,
        ordered: order.ordered,
        next: order
            .next
            .into_iter()
            .map(|group| {
                group
                    .into_iter()
                    .map(|file| {
                        let (candidates, barred) = match file.candidates {
                            Candidates::Any => (None, None),
                            Candidates::Only(places) => (Some(places), None),
                            Candidates::Barred(why) => (Some(Vec::new()), Some(why)),
                        };
                        MovingFile {
                            path: file.path,
                            candidates,
                            barred,
                        }
                    })
                    .collect()
            })
            .collect(),
        more: order.more,
    }
}

/// Every broken rule of the code of `declared`, into `report`, with what is printed apart from what fails (the
/// approvals, the comments tied to an issue). The comments that may make the type checker check less are returned, as
/// warnings.
fn code(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    page: Option<&str>,
    part_tests: Vec<(String, TestFiles)>,
    report: &mut Report,
) -> io::Result<Vec<Warning>> {
    let mut runs = read_parts(tree, parsers, declared)?;
    report_lines(declared, &mut runs, part_tests, report);
    let reads: Vec<_> = runs
        .iter()
        .flat_map(|(_, run)| run.layers.direction.reads.iter().cloned())
        .collect();
    let listed = crate::readers::problems(tree, declared, &reads);
    let approvals = crate::approvals::read(tree)?;
    // Across the parts, and against the ones the project keeps
    let mut copies = crate::copies::problems(tree, parsers, declared, &approvals.copies)?;
    // The copies are among them for the baseline alone: what the approvals keep of them is judged already
    let forbidden: Vec<_> = runs
        .iter()
        .flat_map(|(_, run)| run.layers.forbidden())
        .chain(&copies.forbidden)
        .cloned()
        .collect();
    let sorted = sort(&forbidden, &approvals.entries);
    // Taken out before the baseline sees it, which freezes none: it is approved or fails
    let (unapproved_html, unapproved): (Vec<_>, Vec<_>) = sorted
        .forbidden
        .iter()
        .copied()
        .partition(|f| f.rule == Rule::RawHtml);
    let frozen = crate::baseline::read(tree)?;
    let mut rest = baseline::sort(&unapproved, frozen.entries());
    if copies.unread {
        rest = rest.but_copies();
    }
    layer_findings(
        declared,
        page,
        &mut runs,
        &rest.forbidden,
        &mut copies,
        report,
    );
    broken(
        report,
        page,
        domain::dependencies::HEADING,
        &[Said::Dependencies],
        runs.iter_mut()
            .flat_map(|(view, run)| said(view, std::mem::take(&mut run.manifests.found))),
    );
    broken(
        report,
        page,
        domain::locked::HEADING,
        &[Said::Locked],
        runs.iter_mut()
            .flat_map(|(view, run)| said(view, std::mem::take(&mut run.locked))),
    );
    let listings: BTreeMap<String, Listing> = runs
        .iter()
        .flat_map(|(_, run)| run.manifests.listings.clone())
        .collect();
    report.findings.extend(under(
        domain::pin::HEADING,
        crate::pin::problems(tree, parsers, declared, &listings)?,
    ));
    approval_findings(&approvals, &sorted, &mut copies, declared, page, report);
    baseline_findings(&frozen, &rest, page, report);
    report
        .findings
        .extend(under(domain::readers::HEADING, listed));
    report.approved = shown_all(&sorted);
    report
        .approved
        .append(&mut std::mem::take(&mut copies.judged.shown));
    report.approved.sort();
    report.approved.dedup();
    marker_findings(declared, &mut runs, report);
    Ok(source_findings(
        declared,
        page,
        &mut runs,
        &unapproved_html,
        report,
    ))
}

/// What each check reads of each part of the project, in the order of the parts.
fn read_parts<'a>(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &'a Declared,
) -> io::Result<Vec<(&'a Declared, Run)>> {
    per_view(tree, declared, |tree, view| {
        Ok(Run {
            layers: LayerChecks::read(tree, parsers, view)?,
            // The manifests the dependencies check read are read no more by the check of the pin of Rotproof
            manifests: crate::dependencies::checked(tree, parsers, view)?,
            locked: crate::locked::problems(tree, view)?,
            comments: crate::markers::problems(tree, parsers, view)?,
            environment: crate::environment::problems(tree, parsers, view)?,
            sizes: crate::sizes::measure(tree, parsers, view, None)?,
        })
    })
}

/// The lines `rotproof check` says of the code on every run, into `report`: each part's apart, with the tests counted
/// in it, or those of a project that declares no part.
fn report_lines(
    declared: &Declared,
    runs: &mut [(&Declared, Run)],
    mut part_tests: Vec<(String, TestFiles)>,
    report: &mut Report,
) {
    if declared.is_parted() {
        for (view, run) in runs {
            let root = view.part.clone().unwrap_or_default();
            let tests = part_tests
                .iter()
                .position(|(part, _)| *part == root)
                .map(|at| part_tests.remove(at).1);
            report.parts.push(part_lines(run, tests, root));
        }
    } else if let Some((_, run)) = runs.first_mut() {
        // The tests of a project that declares no part are in the report already, from its structure check
        let lines = part_lines(run, None, String::new());
        report.moving = lines.moving;
        report.outside = lines.outside;
        report.sizes = lines.sizes;
        report.templates = lines.templates;
        report.io_net = lines.io_net;
    }
}

/// What a forbidden import says, after the name of the part whose root holds its file.
fn named(declared: &Declared, f: &Forbidden) -> String {
    let part = declared.part_of(&f.file).map(Declared::said_of);
    format!("{}{}", part.unwrap_or_default(), f.detail)
}

/// What the checks of the layers found, into `report`, each under its heading: the direction, the code no check reads,
/// the I/O of the inner layers, the raw and the validated types, and the copies of a function. `left` holds the
/// forbidden imports and the copies that neither an approval nor the baseline keeps, but for the raw HTML, which is
/// said beside its approvals.
fn layer_findings(
    declared: &Declared,
    page: Option<&str>,
    runs: &mut [(&Declared, Run)],
    left: &[&Forbidden],
    copies: &mut Copies,
    report: &mut Report,
) {
    let of_rule = |is: fn(&Rule) -> bool| {
        left.iter()
            .filter(move |f| is(&f.rule))
            .map(|f| named(declared, f))
            .collect::<Vec<_>>()
    };
    broken(
        report,
        page,
        domain::direction::HEADING,
        &rules_of_imports(declared),
        runs.iter_mut()
            .flat_map(|(view, run)| said(view, std::mem::take(&mut run.layers.direction.problems)))
            .chain(of_rule(|rule| *rule == Rule::Direction)),
    );
    broken(
        report,
        page,
        UNREAD_HEADING,
        &[Said::Structure],
        runs.iter()
            .flat_map(|(view, run)| said(view, unread_findings(&run.layers.direction.unread))),
    );
    broken(
        report,
        page,
        UNSEEN_HEADING,
        &[Said::Structure],
        runs.iter()
            .flat_map(|(view, run)| said(view, unseen_findings(&run.layers.direction.unseen))),
    );
    broken(
        report,
        page,
        domain::inner_io::HEADING,
        &[Said::InnerIo, Said::Packages],
        runs.iter_mut()
            .flat_map(|(view, run)| said(view, std::mem::take(&mut run.layers.io.problems)))
            .chain(of_rule(|rule| matches!(rule, Rule::InnerIo { .. }))),
    );
    broken(
        report,
        page,
        domain::raw_types::HEADING,
        &[Said::RawTypes],
        runs.iter_mut()
            .flat_map(|(view, run)| said(view, std::mem::take(&mut run.layers.raw.problems)))
            .chain(of_rule(|rule| *rule == Rule::RawType)),
    );
    broken(
        report,
        page,
        domain::validated_types::HEADING,
        &[Said::ValidatedTypes],
        runs.iter_mut()
            .flat_map(|(view, run)| said(view, std::mem::take(&mut run.layers.validated.problems)))
            .chain(of_rule(|rule| *rule == Rule::ValidatedType)),
    );
    let copied: Vec<&Forbidden> = left
        .iter()
        .copied()
        .filter(|f| matches!(f.rule, Rule::Copy(_)))
        .collect();
    let copied = copies.said(&copied);
    broken(
        report,
        page,
        domain::copies::HEADING,
        &[Said::Copies],
        std::mem::take(&mut copies.problems)
            .into_iter()
            .chain(copied),
    );
    broken(
        report,
        page,
        domain::kept_copies::HEADING,
        &[Said::Copies],
        std::mem::take(&mut copies.judged.differing),
    );
}

/// The entries of the approvals file that are wrong or match nothing, and more of them than `approved_max` allows, into
/// `report`.
fn approval_findings(
    approvals: &Approvals,
    sorted: &approvals::Sorted,
    copies: &mut Copies,
    declared: &Declared,
    page: Option<&str>,
    report: &mut Report,
) {
    broken(
        report,
        page,
        domain::approvals::HEADING,
        &[Said::Approvals],
        approvals
            .problems
            .iter()
            .cloned()
            .chain(sorted.stale.iter().map(|entry| stale(entry)))
            .chain(std::mem::take(&mut copies.judged.of_two))
            .chain(copies.judged.loose.iter().map(|(at, units)| {
                domain::kept_copies::loose(&approvals.copies.apart[*at], units)
            })),
    );
    broken(
        report,
        page,
        domain::approvals::MAX_HEADING,
        &[Said::Approvals],
        over_limit(approvals.count(), declared.declaration.approved_max),
    );
}

/// The entries of the baseline that are wrong or match nothing, and more of them than its count, into `report`, with
/// the line that says how many remain.
fn baseline_findings(
    frozen: &Frozen,
    rest: &baseline::Sorted,
    page: Option<&str>,
    report: &mut Report,
) {
    broken(
        report,
        page,
        baseline::HEADING,
        &[Said::Baseline],
        frozen
            .problems
            .iter()
            .cloned()
            .chain(rest.stale.iter().map(|entry| baseline::stale(entry)))
            .chain(
                rest.of_two
                    .iter()
                    .map(|(entry, keys)| baseline::of_two(entry, keys)),
            ),
    );
    broken(
        report,
        page,
        baseline::COUNT_HEADING,
        &[Said::Baseline],
        frozen
            .baseline
            .as_ref()
            .and_then(|b| baseline::over_count(b.entries.len(), b.count)),
    );
    report.baseline = frozen
        .baseline
        .as_ref()
        .map(|b| baseline::remaining(b.entries.len()));
}

/// The markers in the comments of the code, into `report`, and the comments tied to an issue.
fn marker_findings(declared: &Declared, runs: &mut [(&Declared, Run)], report: &mut Report) {
    // The markers of every part, as one check: the heading says the words found in any of them
    let mut markers = Markers::default();
    for (view, run) in runs {
        let own = &mut run.comments.markers;
        markers
            .found
            .extend(said(view, std::mem::take(&mut own.found)));
        markers
            .knowledge
            .extend(said(view, std::mem::take(&mut own.knowledge)));
        for &word in &own.words {
            if !markers.words.contains(&word) {
                markers.words.push(word);
            }
        }
        report
            .linked
            .extend(
                std::mem::take(&mut own.linked)
                    .into_iter()
                    .map(|linked| LinkedTodo {
                        path: linked.path,
                        line: linked.line,
                        reference: linked.reference,
                    }),
            );
    }
    markers
        .words
        .sort_by_key(|word| MARKERS.iter().position(|marker| marker == word));
    // In the order of the path, then of the line, which a CI step reads, with no sort here for one part: the tree gives
    // the files in the byte order of their paths (`Tree::files`), and a file's lines come in the order of the file.
    // The parts are read one after the other, so a project that declares some puts them in order
    if declared.is_parted() {
        report
            .linked
            .sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
    }
    report
        .findings
        .extend(under(markers.heading(declared.todo_link), markers.found));
    report
        .findings
        .extend(under(KNOWLEDGE_HEADING, markers.knowledge));
}

/// What the checks of the source files found beside the layers and the markers, into `report`: who reads the
/// environment, the HTML written as a string, what switches the type checker off, `unsafe` with no reason and nesting
/// that is too deep. `unapproved_html` is the one place that writes HTML, when no approval holds it. The comments that
/// may make the checker check less are returned, as warnings.
fn source_findings(
    declared: &Declared,
    page: Option<&str>,
    runs: &mut [(&Declared, Run)],
    unapproved_html: &[&Forbidden],
    report: &mut Report,
) -> Vec<Warning> {
    broken(
        report,
        page,
        domain::environment::HEADING,
        &[Said::Environment],
        runs.iter_mut()
            .flat_map(|(view, run)| said(view, std::mem::take(&mut run.environment))),
    );
    broken(
        report,
        page,
        domain::raw_html::heading(),
        &[Said::RawHtml],
        runs.iter_mut()
            .flat_map(|(view, run)| said(view, std::mem::take(&mut run.layers.html.problems)))
            .chain(unapproved_html.iter().map(|f| named(declared, f))),
    );
    broken(
        report,
        page,
        domain::suppressions::HEADING,
        &[Said::Suppressions],
        runs.iter_mut()
            .flat_map(|(view, run)| said(view, std::mem::take(&mut run.comments.silenced))),
    );
    broken(
        report,
        page,
        domain::safety::HEADING,
        &[Said::Safety],
        runs.iter_mut()
            .flat_map(|(view, run)| said(view, std::mem::take(&mut run.comments.unsafe_unsaid))),
    );
    broken(
        report,
        page,
        domain::nesting::heading(),
        &[Said::Structure],
        runs.iter_mut()
            .flat_map(|(view, run)| said(view, std::mem::take(&mut run.comments.deep))),
    );
    warn(
        WEAKENS_HEADING,
        runs.iter_mut()
            .flat_map(|(view, run)| said(view, std::mem::take(&mut run.comments.weakened)))
            .collect::<Vec<_>>(),
    )
    .collect()
}

/// Every broken rule of the files Rotproof writes into the project of `declared`: they are up to this version
/// (`files` in the declaration), the guide and the pages on the layers and on running Rotproof are the ones this
/// version writes (the page on the layers only in a project that has layers), and the project has answered whether
/// its agent reads the guide.
fn rotproof_files(tree: &dyn Tree, declared: &Declared) -> Vec<Finding> {
    let mut found: Vec<Finding> = under(
        "the project's files are up to this version of Rotproof",
        domain::upgrade::problems(
            declared.declaration.files.as_deref(),
            &declared.declaration.declined,
            VERSION,
        ),
    )
    .collect();
    let files = declared.declaration.files.as_deref();
    let guide = domain::guide::guide_of(declared);
    found.extend(under(
        "Rotproof's guide is up to date",
        generated(tree, GUIDE, &guide, files),
    ));
    match domain::guide::layers_page_of(declared) {
        Some(page) => found.extend(under(
            "Rotproof's page on the layers is up to date",
            generated(tree, domain::guide::LAYERS, &page, files),
        )),
        // The page of a project that had layers, left when its stack became none: it describes layers it no longer has
        None => found.extend(under(
            "Rotproof's page on the layers is there only in a project that has layers",
            exactly(tree, domain::guide::LAYERS).ok().map(|_| {
                format!(
                    "left over, {}: {}",
                    guide_command(files, VERSION),
                    domain::guide::LAYERS
                )
            }),
        )),
    }
    found.extend(under(
        "Rotproof's page on running it is up to date",
        generated(tree, RUNNING_PATH, RUNNING, files),
    ));
    // The same judgement as the question `rotproof create` and `rotproof init` ask, so that it cannot be skipped
    found.extend(under(
        domain::pointer::HEADING,
        crate::project::unanswered(tree, declared).map(|_| domain::pointer::unanswered()),
    ));
    found
}

/// What is wrong with the file Rotproof generates at `path`, whose text is to be `text`, with the command that writes
/// it again: nothing when it is that text.
fn generated(tree: &dyn Tree, path: &str, text: &str, files: Option<&str>) -> Option<String> {
    let written = read_exact(tree, path);
    if written.as_deref() == Some(text) {
        return None;
    }
    let state = if written.is_some() {
        "out of date"
    } else {
        "missing"
    };
    Some(format!(
        "{state}, {}: {path}",
        guide_command(files, VERSION)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use domain::bodies::Body;
    use domain::code::{Import, Manifest, Source};
    use domain::definitions::Definition;
    use domain::dependencies::Listing;
    use domain::landing::Aliases;
    use domain::layers::Language;
    use infrastructure::outbound::readers::{Readers, Remembering};
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// Readers that count how many times each path is asked of the readers of code.
    #[derive(Default)]
    struct Counting {
        asked: RefCell<BTreeMap<String, usize>>,
    }

    impl Counting {
        fn count(&self, path: &str) {
            *self.asked.borrow_mut().entry(path.to_string()).or_default() += 1;
        }
    }

    impl Parsers for Counting {
        fn python(&self, source: &str, path: &str) -> Source<Vec<String>> {
            self.count(path);
            Readers.python(source, path)
        }

        fn outline(
            &self,
            language: Language,
            source: &str,
            path: &str,
        ) -> Result<Vec<Definition>, (usize, String)> {
            Readers.outline(language, source, path)
        }

        fn bodies(
            &self,
            language: Language,
            source: &str,
            path: &str,
        ) -> Result<Vec<Body>, (usize, String)> {
            Readers.bodies(language, source, path)
        }

        fn typescript(&self, source: &str, path: &str) -> Source<Import> {
            self.count(path);
            Readers.typescript(source, path)
        }

        fn typescript_aliases(
            &self,
            tree: &dyn Tree,
            home: &str,
            roots: &[String],
        ) -> io::Result<Aliases> {
            Readers.typescript_aliases(tree, home, roots)
        }

        fn manifest(&self, source: &str) -> Result<Manifest, (usize, String)> {
            Readers.manifest(source)
        }

        fn listing(&self, language: Language, source: &str) -> Result<Listing, (usize, String)> {
            Readers.listing(language, source)
        }
    }

    /// How many times each file of code was asked of the readers of code when `rotproof check` ran over `files`, with
    /// readers that remember what they read or that do not.
    fn asked(stack: &str, files: &[(&str, &str)], remember: bool) -> BTreeMap<String, usize> {
        let declaration = format!(
            "stack = \"{stack}\"\nareas = []\nui_design = \"none\"\nmoving = [\"legacy\"]\nfiles = \"2.0.0\"\n"
        );
        let mut all = vec![(".config/rotproof.toml", declaration.as_str())];
        all.extend_from_slice(files);
        let tree = Fake::new(&all);
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-15T12:00:00+09:00").unwrap();
        if remember {
            let readers = Remembering::new(Counting::default());
            check(&tree, &readers, now).unwrap();
            readers.inner().asked.take()
        } else {
            let readers = Counting::default();
            check(&tree, &readers, now).unwrap();
            readers.asked.take()
        }
    }

    #[test]
    fn a_run_reads_each_file_of_python_code_once_the_code_that_is_moving_included() {
        let files = [
            (
                "domain/a.py",
                "import os\nfrom legacy import old\n\n\nclass A:\n    def go(self):\n        return os.getcwd()\n",
            ),
            ("application/b.py", "import json\nfrom domain import a\n"),
            ("protocol/inbound/p.py", "from typing import Any\nx: Any\n"),
            ("legacy/old.py", "import shutil\nimport legacy.older\n"),
            ("legacy/older.py", "import sys\n"),
            ("tests/test_a.py", "import domain.a\n"),
            ("__main__.py", "import application.b\n"),
        ];
        let once = asked("python", &files, true);
        for path in [
            "domain/a.py",
            "application/b.py",
            "protocol/inbound/p.py",
            "legacy/old.py",
            "legacy/older.py",
        ] {
            assert_eq!(once.get(path), Some(&1), "{path}: {once:?}");
        }
        assert!(once.values().all(|times| *times == 1), "{once:?}");
        // The same run with readers that forget asks for some files again and again, which this test would see
        let forgetting = asked("python", &files, false);
        assert!(
            forgetting.values().any(|times| *times > 1),
            "{forgetting:?}"
        );
    }

    #[test]
    fn a_run_reads_each_file_of_typescript_code_once_the_code_that_is_moving_included() {
        let files = [
            (
                "src/domain/a.ts",
                "import fs from 'node:fs';\nimport { old } from '../../legacy/old';\n",
            ),
            ("src/application/b.ts", "import { a } from '../domain/a';\n"),
            ("src/protocol/inbound/p.ts", "export type T = Array<any>;\n"),
            (
                "legacy/old.ts",
                "import path from 'node:path';\nimport { older } from './older';\n",
            ),
            ("legacy/older.ts", "export const older = 1;\n"),
            ("package.json", "{\"name\":\"x\"}\n"),
        ];
        let once = asked("typescript", &files, true);
        for path in [
            "src/domain/a.ts",
            "src/application/b.ts",
            "src/protocol/inbound/p.ts",
            "legacy/old.ts",
            "legacy/older.ts",
        ] {
            assert_eq!(once.get(path), Some(&1), "{path}: {once:?}");
        }
        assert!(once.values().all(|times| *times == 1), "{once:?}");
        let forgetting = asked("typescript", &files, false);
        assert!(
            forgetting.values().any(|times| *times > 1),
            "{forgetting:?}"
        );
    }

    const APPROVED: &str = "[[kept]]\nfrom = \"protocol/inbound/a.py\"\nimport = \"typing.Any\"\nreason = \"r\"\n\
                            approved = { by = \"someone\", at = \"2026-10-06T09:00:00+09:00\" }\n";

    /// What `rotproof check` says of a Python project that holds `files`, under the heading of the raw types and
    /// under the one of the approvals that match nothing, and the lines it prints for the approvals and the baseline.
    fn raw_types_said(
        files: &[(&str, &str)],
    ) -> (Vec<String>, Vec<String>, Vec<String>, Option<String>) {
        let mut all = vec![(
            ".config/rotproof.toml",
            "stack = \"python\"\nareas = []\nui_design = \"none\"\n",
        )];
        all.extend_from_slice(files);
        let tree = Fake::new(&all);
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-15T12:00:00+09:00").unwrap();
        let report = check(&tree, &Readers, now).unwrap();
        let under = |heading: &str| -> Vec<String> {
            report
                .findings
                .iter()
                .filter(|f| f.check == heading)
                .map(|f| f.detail.clone())
                .collect()
        };
        (
            under(domain::raw_types::HEADING),
            under("every approval matches a forbidden import or a copy"),
            report.approved,
            report.baseline,
        )
    }

    #[test]
    fn a_raw_type_of_protocol_fails_under_its_own_heading_with_the_line_of_code() {
        let (raw, _, _, _) = raw_types_said(&[(
            "protocol/inbound/a.py",
            "from typing import Any\n\n\ndef f(x: Any) -> int: ...\n",
        )]);
        assert_eq!(
            raw,
            ["protocol/inbound/a.py:4: typing.Any\ndef f(x: Any) -> int: ..."]
        );
        assert!(
            domain::raw_types::HEADING
                .starts_with("the protocol layer and its levels write no raw type")
        );
        // Another layer writes the same and passes
        let (raw, _, _, _) = raw_types_said(&[("domain/a.py", "from typing import Any\nx: Any\n")]);
        assert!(raw.is_empty(), "{raw:?}");
    }

    #[test]
    fn an_approval_passes_a_raw_type_by_its_name_and_is_printed_and_a_stale_one_fails() {
        let source = "from typing import Any\nx: Any\ny: Any\nz: object\n";
        let (raw, stale, approved, _) = raw_types_said(&[
            ("protocol/inbound/a.py", source),
            (domain::approvals::APPROVALS, APPROVED),
        ]);
        // One approval of `typing.Any` covers every line of the file that writes it, and not `object`
        assert_eq!(raw, ["protocol/inbound/a.py:4: object\nz: object"]);
        assert!(stale.is_empty(), "{stale:?}");
        assert_eq!(
            approved,
            ["typing.Any in protocol/inbound/a.py: r (someone, 2026-10-06T09:00:00+09:00)"]
        );
        // Once the file writes none, the approval matches nothing and fails
        let (raw, stale, _, _) = raw_types_said(&[
            ("protocol/inbound/a.py", "x: int = 1\n"),
            (domain::approvals::APPROVALS, APPROVED),
        ]);
        assert!(raw.is_empty(), "{raw:?}");
        assert_eq!(stale.len(), 1, "{stale:?}");
        assert!(
            stale[0].contains(
                "approved, but no such forbidden import: typing.Any in protocol/inbound/a.py"
            ),
            "{stale:?}"
        );
    }

    #[test]
    fn the_baseline_freezes_a_raw_type_and_fails_the_next_one() {
        let frozen =
            "count = 1\n\n[[entry]]\nfrom = \"protocol/inbound/a.py\"\nimport = \"typing.Any\"\n";
        let files = |source| {
            vec![
                ("protocol/inbound/a.py", source),
                (domain::baseline::BASELINE, frozen),
            ]
        };
        let (raw, _, _, line) = raw_types_said(&files("from typing import Any\nx: Any\n"));
        assert!(raw.is_empty(), "{raw:?}");
        assert!(line.is_some());
        // Another name in the file is new
        let (raw, _, _, _) = raw_types_said(&files("from typing import Any\nx: Any\ny: object\n"));
        assert_eq!(raw, ["protocol/inbound/a.py:3: object\ny: object"]);
    }

    /// Every finding `rotproof check` prints under `heading` for a project of `stack` that holds `files`, with its
    /// declaration `declaration` after the stack.
    fn found_under(
        heading: &str,
        stack: &str,
        declaration: &str,
        files: &[(&str, &str)],
    ) -> Vec<String> {
        // A repository of records only has no screens to declare
        let ui = if stack == "none" {
            ""
        } else {
            "ui_design = \"none\"\n"
        };
        let text = format!("stack = \"{stack}\"\nareas = []\n{ui}{declaration}");
        let mut all = vec![(".config/rotproof.toml", text.as_str())];
        all.extend_from_slice(files);
        let tree = Fake::new(&all);
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-15T12:00:00+09:00").unwrap();
        let report = check(&tree, &Readers, now).unwrap();
        report
            .findings
            .iter()
            .filter(|f| f.check == heading)
            .map(|f| f.detail.clone())
            .collect()
    }

    #[test]
    fn a_pin_of_another_version_fails_under_its_own_heading_and_no_approval_or_baseline_keeps_it() {
        let pinned = "[project]\nname = \"x\"\ndependencies = []\n[dependency-groups]\ndev = [\"rotproof==0.0.1\"]\n";
        let found = |extra: &[(&str, &str)]| {
            let mut files = vec![("pyproject.toml", pinned), ("uv.lock", "")];
            files.extend_from_slice(extra);
            found_under(domain::pin::HEADING, "python", "", &files)
        };
        let expected =
            format!("pyproject.toml:5: pins rotproof 0.0.1, and this Rotproof is {VERSION}");
        let said = found(&[]);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with(&expected), "{said:?}");
        // An approval and a baseline entry for the same words keep nothing: a pin is no import
        let approved = "[[kept]]\nfrom = \"pyproject.toml\"\nimport = \"rotproof==0.0.1\"\nreason = \"r\"\n\
                        approved = { by = \"someone\", at = \"2026-10-06T09:00:00+09:00\" }\n";
        let said = found(&[(domain::approvals::APPROVALS, approved)]);
        assert_eq!(said.len(), 1, "{said:?}");
        let frozen =
            "count = 1\n\n[[entry]]\nfrom = \"pyproject.toml\"\nimport = \"rotproof==0.0.1\"\n";
        let said = found(&[(domain::baseline::BASELINE, frozen)]);
        assert_eq!(said.len(), 1, "{said:?}");
        // The version that runs passes, and so does no pin at all
        let ours = format!(
            "[dependency-groups]\ndev = [\"rotproof=={}\"]\n",
            domain::version::pep440_spelling(VERSION)
        );
        let said = found_under(
            domain::pin::HEADING,
            "python",
            "",
            &[("pyproject.toml", &ours), ("uv.lock", "")],
        );
        assert!(said.is_empty(), "{said:?}");
        let said = found_under(
            domain::pin::HEADING,
            "python",
            "",
            &[
                ("pyproject.toml", "[project]\nname = \"x\"\n"),
                ("uv.lock", ""),
            ],
        );
        assert!(said.is_empty(), "{said:?}");
    }

    #[test]
    fn the_workflow_of_a_project_that_installs_from_the_release_is_checked_for_its_pin() {
        let workflow = "env:\n  ROTPROOF_VERSION: \"0.0.1\"\n";
        let said = found_under(
            domain::pin::HEADING,
            "rust",
            "",
            &[(".github/workflows/ci.yml", workflow)],
        );
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].starts_with(".github/workflows/ci.yml:2: pins rotproof 0.0.1"),
            "{said:?}"
        );
    }

    #[test]
    fn files_newer_than_the_running_rotproof_fail_under_the_heading_of_the_files() {
        let heading = "the project's files are up to this version of Rotproof";
        let said = found_under(heading, "rust", "files = \"99.0.0\"\n", &[]);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].contains("an older Rotproof than the project's files is running"),
            "{said:?}"
        );
        assert!(
            said[0].contains("run the Rotproof the project pins"),
            "{said:?}"
        );
        let said = found_under(heading, "rust", &format!("files = \"{VERSION}\"\n"), &[]);
        assert!(said.is_empty(), "{said:?}");
    }

    #[test]
    fn the_page_on_the_layers_is_left_over_in_a_project_with_no_layers_and_expected_in_one_with_layers()
     {
        let page = "Rotproof's page on the layers is there only in a project that has layers";
        let up_to_date = "Rotproof's page on the layers is up to date";
        let files = format!("files = \"{VERSION}\"\n");
        let old = [(".rotproof/layers.md", "old\n")];
        // Records only, with the page left from when the project had layers: named, with the command that removes it
        assert_eq!(
            found_under(page, "none", &files, &old),
            ["left over, run `rotproof create`: .rotproof/layers.md"]
        );
        // An older version of the files is told to run `rotproof init`, as for every file Rotproof writes
        assert_eq!(
            found_under(page, "none", "files = \"2.0.0-rc.1\"\n", &old),
            ["left over, run `rotproof init`: .rotproof/layers.md"]
        );
        // No page, nothing to name; and the page is never asked for there
        assert!(found_under(page, "none", &files, &[]).is_empty());
        assert!(found_under(up_to_date, "none", &files, &[]).is_empty());
        // A project with layers is judged as before, and its page is not left over
        assert!(found_under(page, "rust", &files, &old).is_empty());
        assert_eq!(
            found_under(up_to_date, "rust", &files, &old),
            ["out of date, run `rotproof create`: .rotproof/layers.md"]
        );
        assert_eq!(
            found_under(up_to_date, "rust", &files, &[]),
            ["missing, run `rotproof create`: .rotproof/layers.md"]
        );
    }
}
