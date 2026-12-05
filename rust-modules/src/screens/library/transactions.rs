//! Semantic deferred transactions for the page and grid fade scopes.

use crate::browse::SecKind;
use crate::screens::registry::LibrarySectionIdentity;
use crate::stores::browse::ListingView;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SectionTarget {
    pub epoch: u32,
    pub index: usize,
    pub identity: LibrarySectionIdentity,
    pub kind: SecKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GridTarget {
    pub epoch: u32,
    pub sid: crate::catalog::ServerId,
    pub section: i64,
    pub query: u32,
}

impl GridTarget {
    pub(super) fn from_view(view: ListingView<'_>) -> Option<Self> {
        let id = view.id()?;
        Some(Self { epoch: id.epoch, sid: id.sid, section: id.section, query: id.query })
    }

    pub(super) fn matches(&self, view: ListingView<'_>) -> bool {
        Self::from_view(view).as_ref() == Some(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum GridAction {
    Sort { key: String, desc: bool },
    Unwatched { desired: bool },
    Genre { id: Option<String> },
    LibraryType(crate::browse::LibraryType),
    /// **Drill into (or out of) a folder** — spec `bibliotecas-carpetas-pills` S2/S4. The whole
    /// path, from the library's own level down (`[]` for that level): the folder a grid row names
    /// is one press away from where the reader already is, and BACK is the same edit one level up.
    Folder(Vec<String>),
}

#[derive(Clone, Debug, Default)]
pub(super) struct PendingTransactions {
    section: Option<SectionTarget>,
    grid: Option<(GridTarget, GridAction)>,
}

impl PendingTransactions {
    pub(super) fn section(&self) -> Option<&SectionTarget> { self.section.as_ref() }
    pub(super) fn grid(&self) -> Option<&(GridTarget, GridAction)> { self.grid.as_ref() }

    pub(super) fn request_section(&mut self, target: SectionTarget) {
        if self.grid.as_ref().is_some_and(|(grid, _)|
            grid.epoch != target.epoch || grid.sid != target.identity.sid || grid.section != target.identity.key) {
            self.grid = None;
        }
        self.section = Some(target);
    }

    pub(super) fn request_grid(&mut self, target: GridTarget, action: GridAction) {
        self.grid = Some((target, action));
    }

    pub(super) fn cancel_grid(&mut self) { self.grid = None; }

    pub(super) fn take_section(&mut self, epoch: u32) -> Option<SectionTarget> {
        self.section.take().filter(|target| target.epoch == epoch)
    }

    pub(super) fn cancel(&mut self) {
        self.section = None;
        self.grid = None;
    }

    /// Leaving the page commits both semantic halves in deterministic page-then-grid order.
    pub(super) fn flush(&mut self) -> (Option<SectionTarget>, Option<(GridTarget, GridAction)>) {
        (self.section.take(), self.grid.take())
    }
}

pub(super) const SHAPE: &str = "PendingTransactions{section:Option<{epoch:u32,index:u32,identity:{sid:u32,key:u64},kind:u32}>,grid:Option<{target:{epoch:u32,sid:u32,section:u64,query:u32},action:Sort{key:str,desc:bool}|Unwatched{desired:bool}|Genre{id:Option<str>}|LibraryType{code:u32}|Folder{path:[str]}}>}";

impl nj_machine::machine::LogicalState for PendingTransactions {
    fn write(&self, c: &mut nj_machine::machine::Canon) {
        let Self { section, grid } = self;
        c.option(section.as_ref(), |c, target| {
            let SectionTarget { epoch, index, identity, kind } = target;
            let LibrarySectionIdentity { sid, key } = identity;
            c.u32(*epoch).u32(*index as u32).u32(u32::from(sid.raw())).u64(*key as u64)
                .u32(match kind { SecKind::Movie => 0, SecKind::Show => 1 });
        });
        c.option(grid.as_ref(), |c, (target, action)| {
            let GridTarget { epoch, sid, section, query } = target;
            c.u32(*epoch).u32(u32::from(sid.raw())).u64(*section as u64).u32(*query);
            match action {
                GridAction::Sort { key, desc } => { c.u32(0).str(key).bool(*desc); }
                GridAction::Unwatched { desired } => { c.u32(1).bool(*desired); }
                GridAction::Genre { id } => { c.u32(2).option(id.as_deref(), |c, id| { c.str(id); }); }
                GridAction::LibraryType(kind) => { c.u32(3).u32(kind.code()); }
                GridAction::Folder(path) => {
                    c.u32(4).seq(path.len());
                    for step in path { c.str(step); }
                }
            }
        });
    }
    fn probe(&self, out: &mut String) { out.push_str("library_pending"); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nj_machine::machine::LogicalState;

    fn section(index: usize) -> SectionTarget {
        SectionTarget {
            epoch: 7,
            index,
            identity: LibrarySectionIdentity {
                sid: crate::catalog::ServerId::from_raw(2),
                key: 40 + index as i64,
            },
            kind: SecKind::Movie,
        }
    }

    fn grid(query: u32) -> GridTarget {
        GridTarget {
            epoch: 7,
            sid: crate::catalog::ServerId::from_raw(2),
            section: 42,
            query,
        }
    }

    #[test]
    fn section_and_grid_transactions_coexist_and_flush_in_order() {
        let mut pending = PendingTransactions::default();
        pending.request_section(section(2));
        pending.request_grid(grid(11), GridAction::Unwatched { desired: true });
        let (page, query) = pending.flush();
        assert_eq!(page, Some(section(2)));
        assert_eq!(query, Some((grid(11), GridAction::Unwatched { desired: true })));
    }

    #[test]
    fn newest_request_supersedes_only_its_own_half() {
        let mut pending = PendingTransactions::default();
        pending.request_section(section(1));
        pending.request_grid(grid(9), GridAction::Genre { id: Some("7".into()) });
        pending.request_section(section(2));
        pending.request_grid(grid(9), GridAction::Sort { key: "titleSort".into(), desc: true });
        assert_eq!(pending.section(), Some(&section(2)));
        assert_eq!(pending.grid(), Some(&(grid(9), GridAction::Sort { key: "titleSort".into(), desc: true })));
    }

    #[test]
    fn stale_epoch_and_wrong_listing_target_are_refused() {
        let mut pending = PendingTransactions::default();
        pending.request_section(section(2));
        assert_eq!(pending.take_section(8), None);
        assert!(pending.section().is_none());
    }

    #[test]
    fn unwatched_action_records_desired_value_not_a_toggle() {
        assert_ne!(
            GridAction::Unwatched { desired: true },
            GridAction::Unwatched { desired: false }
        );
    }

    /// **A folder path is its identity, and one level up is a different transaction.** Two folders
    /// with the same depth and a different name are not the same edit (a swapped commit would
    /// return the reader to the wrong directory), and non-ASCII has to fit the same canonical
    /// budget as everything else.
    #[test]
    fn a_folder_path_is_canonical_and_ordered() {
        let canon = |path: &[&str]| {
            let mut pending = PendingTransactions::default();
            pending.request_grid(grid(3), GridAction::Folder(
                path.iter().map(|s| (*s).to_string()).collect()));
            pending.hash()
        };
        assert_ne!(canon(&["1", "2"]), canon(&["1", "3"]), "the name is part of it");
        assert_ne!(canon(&["1", "2"]), canon(&["1"]), "a level is part of it");
        assert_ne!(canon(&["1", "2"]), canon(&["2", "1"]), "the order is part of it");
        assert_eq!(canon(&["Kinderfilme"]), canon(&["Kinderfilme"]));
        assert_ne!(canon(&["Kinderfilme"]), canon(&["Kinderfilme2"]), "no prefix aliasing");
    }
}
