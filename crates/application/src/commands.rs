//! The input port of `protocol.inbound`, implemented: each command opens the project at its root through the machine
//! `composition` passes in, and runs its use case.

use std::path::Path;

use domain::approvals::{APPROVALS, Approved, Kept};
use domain::baseline::BASELINE;
use domain::declaration::{DECLARATION, MISSING};
use domain::layers::RECORDS_ONLY;
use domain::markers::{MARKERS, joined_with_or};
use domain::readers::FILE;
use domain::version::VERSION;
use domain::written::By;
use protocol::inbound::{
    BaselinePruned, Baselined, Commands, Indexed, Initialized, KeptCopy, LogEntry, Logged, Made,
    Names, NewDocument, Pinned, PrunedEntry, Report, Sizes, Started,
};
use protocol::outbound::{Files, Machine};

use crate::readers::Change;

/// Every command of Rotproof, on `machine`.
pub struct Rotproof<'a> {
    machine: &'a dyn Machine,
}

impl<'a> Rotproof<'a> {
    pub fn new(machine: &'a dyn Machine) -> Self {
        Rotproof { machine }
    }
}

impl Rotproof<'_> {
    /// An approval by `by`, now.
    fn signed(&self, by: &str) -> Approved {
        Approved {
            by: by.to_string(),
            at: self
                .machine
                .now()
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        }
    }

    /// Write the list of who reads the shared units, or take it away, and say which into `written` or `removed`.
    fn list_readers(
        &self,
        files: &dyn Files,
        written: &mut Vec<String>,
        removed: &mut Vec<String>,
    ) -> Result<(), String> {
        match crate::readers::refresh(files, self.machine.parsers(), files)? {
            Some(Change::Written) => written.push(FILE.to_string()),
            Some(Change::Removed) => removed.push(FILE.to_string()),
            None => {}
        }
        Ok(())
    }
}

impl Commands for Rotproof<'_> {
    fn names(&self) -> Names {
        Names {
            version: VERSION,
            declaration: DECLARATION,
            approvals: APPROVALS,
            baseline: BASELINE,
            records_only: RECORDS_ONLY,
            markers: joined_with_or(&MARKERS),
        }
    }

    fn init(
        &self,
        root: &Path,
        stack: Option<&str>,
        ui: Option<&str>,
    ) -> Result<Initialized, String> {
        let files = self.machine.files(root);
        let mut initialized =
            crate::init::init(&*files, &*files, stack, ui, &files.name()?, VERSION)?;
        // An upgrade makes what the project lacks as `rotproof create` does, so it writes the list too, and drafts the
        // document of the units once, which reads the imports between them
        if let Initialized::Upgraded(upgraded) = &mut initialized {
            let made = &mut upgraded.made;
            crate::validated_types::allow(
                &*files,
                self.machine.parsers(),
                &*files,
                &mut made.added,
            )?;
            self.list_readers(&*files, &mut made.written, &mut made.removed)?;
            crate::init::draft(&*files, self.machine.parsers(), &*files, upgraded)?;
            crate::init::pinned(&*files, self.machine.parsers(), upgraded, VERSION)?;
            crate::init::note_map(&*files, upgraded);
        }
        Ok(initialized)
    }

    fn create(&self, root: &Path, yes: bool, install: Option<&str>) -> Result<Made, String> {
        let files = self.machine.files(root);
        let mut made = crate::create::create(&*files, &*files, &files.name()?, yes, install)?;
        // The package of a kind validated_types names, allowed for protocol.inbound, which needs the readers
        crate::validated_types::allow(&*files, self.machine.parsers(), &*files, &mut made.added)?;
        self.list_readers(&*files, &mut made.written, &mut made.removed)?;
        Ok(made)
    }

    fn check(&self, root: &Path) -> Result<Report, String> {
        let files = self.machine.files(root);
        // Without a declaration nothing can be checked against it: that is no broken rule, as a file that cannot be
        // read is none, and CI tells a project that has not adopted Rotproof from one that breaks its rules
        if crate::declaration::parsed(&*files)
            .map_err(|e| e.to_string())?
            .is_none()
        {
            return Err(MISSING.into());
        }
        crate::check::check(&*files, self.machine.parsers(), self.machine.now())
            .map_err(|e| e.to_string())
    }

    fn sizes(&self, root: &Path) -> Result<Sizes, String> {
        let files = self.machine.files(root);
        let declared = crate::declaration::declared(&*files).map_err(|e| e.to_string())??;
        // What each file imports is the direction check's to read; its verdicts are `rotproof check`'s to say. A
        // project that declares parts is measured part by part, each read as it is by its checks
        let parsers = self.machine.parsers();
        let measured = crate::tree::per_view(&*files, &declared, |tree, view| {
            let direction = crate::direction::read(tree, parsers, view)?;
            crate::sizes::measure(tree, parsers, view, Some(&direction))
        })
        .map_err(|e| e.to_string())?;
        Ok(Sizes {
            units: measured
                .into_iter()
                .flat_map(|(_, sizes)| sizes.units)
                .collect(),
        })
    }

    fn guide(
        &self,
        root: &Path,
        stack: Option<&str>,
        ui: Option<&str>,
        layers: bool,
    ) -> Result<String, String> {
        crate::project::guide_for(&*self.machine.files(root), stack, ui, layers)
    }

    fn index(&self, root: &Path) -> Result<Indexed, String> {
        let files = self.machine.files(root);
        crate::written::refuse(&*files, By::Index, None, &[])?;
        let mut indexed = crate::index::index(&*files, &*files)?;
        self.list_readers(&*files, &mut indexed.written, &mut indexed.removed)?;
        Ok(indexed)
    }

    fn pending(&self, root: &Path, file: &str, import: &str) -> Result<Vec<String>, String> {
        let files = self.machine.files(root);
        let pending = crate::approvals::pending(&*files, self.machine.parsers(), file, import)?;
        Ok(pending.into_iter().map(|f| f.detail).collect())
    }

    fn user_name(&self, root: &Path) -> Option<String> {
        self.machine.user_name(root)
    }

    fn approve(
        &self,
        root: &Path,
        file: &str,
        imports: &[String],
        reason: &str,
        by: &str,
    ) -> Result<String, String> {
        let files = self.machine.files(root);
        let approved = self.signed(by);
        let entries: Vec<Kept> = imports
            .iter()
            .map(|import| Kept {
                from: file.to_string(),
                import: import.clone(),
                reason: reason.to_string(),
                approved: approved.clone(),
            })
            .collect();
        crate::written::refuse(&*files, By::Approve, None, &[])?;
        crate::approvals::approve(&*files, &*files, &entries).map(String::from)
    }

    fn keep_apart(
        &self,
        root: &Path,
        copy: &str,
        reason: &str,
        by: &str,
    ) -> Result<KeptCopy, String> {
        let files = self.machine.files(root);
        crate::written::refuse(&*files, By::Approve, None, &[])?;
        let parsers = self.machine.parsers();
        crate::approvals::keep_apart(&*files, parsers, &*files, copy, reason, self.signed(by))
    }

    fn keep_together(&self, root: &Path, copy: &str, reason: &str) -> Result<KeptCopy, String> {
        let files = self.machine.files(root);
        crate::written::refuse(&*files, By::Approve, None, &[])?;
        let parsers = self.machine.parsers();
        crate::approvals::keep_together(&*files, parsers, &*files, copy, reason)
    }

    fn prune(&self, root: &Path) -> Result<Vec<PrunedEntry>, String> {
        let files = self.machine.files(root);
        crate::written::refuse(&*files, By::Approve, None, &[])?;
        crate::approvals::prune(&*files, self.machine.parsers(), &*files)
    }

    fn baseline(&self, root: &Path) -> Result<Baselined, String> {
        let files = self.machine.files(root);
        crate::written::refuse(&*files, By::Baseline, None, &[])?;
        let done = crate::baseline::baseline(&*files, self.machine.parsers(), &*files)?;
        Ok(Baselined {
            path: done.path.to_string(),
            entries: done.entries,
        })
    }

    fn prune_baseline(&self, root: &Path) -> Result<BaselinePruned, String> {
        let files = self.machine.files(root);
        crate::written::refuse(&*files, By::Baseline, None, &[])?;
        let pruned = crate::baseline::prune(&*files, self.machine.parsers(), &*files)?;
        Ok(BaselinePruned {
            removed: pruned
                .removed
                .into_iter()
                .map(|entry| PrunedEntry {
                    import: entry.import,
                    from: entry.from,
                })
                .collect(),
            count: pruned.count,
        })
    }

    fn pin(&self, root: &Path, document: &str, keys: &[String]) -> Result<Pinned, String> {
        let files = self.machine.files(root);
        crate::follows::pin(&*files, &*files, self.machine.parsers(), document, keys)
    }

    fn start(&self, root: &Path, document: &NewDocument) -> Result<Started, String> {
        let files = self.machine.files(root);
        crate::written::refuse(&*files, By::New, None, &[])?;
        crate::scaffold::start(&*files, &*files, document)
    }

    fn log(&self, root: &Path, entry: &LogEntry) -> Result<Logged, String> {
        let files = self.machine.files(root);
        crate::written::refuse(&*files, By::Log, None, &[])?;
        crate::log::write(&*files, &*files, self.machine.now(), entry)
    }
}
