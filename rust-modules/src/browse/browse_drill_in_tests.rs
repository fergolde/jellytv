//! **Drill-in** — spec `bibliotecas-carpetas-pills` S2/S4: "cuando accedo por el submenu no veo ni
//! el titulo ni esta organizado por bibliotecas te sueltan todos los archivos"; "cuando por ejemplo
//! selecciono documentales lo trata como una carpeta, luego tengo varias carpetas o videos sueltos".
//!
//! The API half is pinned where it lives: `jf::api` asks ONE directory (`Recursive=false`) for a
//! library that holds more than one kind of leaf, and for a `parentId` filter it pages the folder
//! that filter names. This module grades the half the STORE owns, which is the width between the
//! two: **the folder is part of the QUERY**, so opening one is a requery of the same section and
//! leaving one restores the library's own listing — never a second section, never a new store.
//!
//! A note on what is observed here. The store's contract to the server is the filter PAIR
//! (`SecState::query_filters`), which `jf::api`'s `listing_parent` is the only reader of, and whose
//! URL that module's own tests pin (`a_directory_page_asks_for_one_folder_and_names_the_paths_that_play`).
//! Grading the pair here is therefore
//! grading the request, and grading it from the store's own state rather than from a fake client
//! keeps the assertion on the value the store would actually send.

use super::*;
use crate::stores::browse::{LibraryWork, QueryEdit, SectionAddress};

/// The four-section, two-source fixture every store contract test uses: source 0 holds
/// `Movies` (key 1, movie kind) and `TV Shows` (key 2, show kind); source 1 repeats both titles.
fn table() -> BrowseState {
    let mut state = BrowseState::default();
    seed_two_source_table_for_owner_test(&mut state);
    state
}

fn address(state: &BrowseState, index: usize) -> SectionAddress {
    SectionAddress {
        epoch: state.table_epoch(),
        sid: state.section_sid(index).expect("a section whose source is in the table"),
        section: state.sections()[index].key,
    }
}

/// One `LibraryWork::Commit` as a screen sends it: `select` names the section, `query` the edit.
fn commit(state: &mut BrowseState, index: usize, select: bool, query: Option<QueryEdit>) -> bool {
    let target = address(state, index);
    let adapter = Arc::new(BrowseAdapter::default());
    state.addressed_with_adapter(&adapter, target, LibraryWork::Commit {
        select, choice: false, query,
    })
}

fn open(state: &mut BrowseState, index: usize, path: &[&str]) -> bool {
    commit(state, index, false, Some(QueryEdit::Folder(path.iter().map(|s| s.to_string()).collect())))
}

/// The TV library, standing on it, at its own level. Its own listing asks for ONE metadata type
/// (`type=2`, the shows), which is the request a folder must not inherit.
fn tv_at_its_root() -> BrowseState {
    let mut state = table();
    assert!(commit(&mut state, 1, true, None), "stand on the TV library");
    assert_eq!(state.cur(), 1);
    assert_eq!(state.states[1].query_filters(SecKind::Show),
        [("type".to_string(), "2".to_string())],
        "the library's own listing asks for its metadata type");
    state
}

/// **Opening a folder requeries the SAME section as that folder** — one query, no second listing
/// and no section switch — and the request names the parent the folder row carried instead of a
/// metadata type.
#[test]
fn opening_a_folder_requeries_that_folder_without_the_library_type() {
    let _guard = nj_base::testlock::serial();
    let mut state = tv_at_its_root();
    let before = state.query_gen();
    let section = state.sections()[1].key;
    assert!(open(&mut state, 1, &["folder-rk"]));
    let view = state.listing_snapshot();
    let view = view.view();
    assert_eq!(view.folder(), ["folder-rk".to_string()]);
    assert_eq!(view.id().expect("a listing").section, section,
        "a drill-in is the same section, so the section table and the pins do not move");
    assert_eq!(state.query_gen(), before.wrapping_add(1), "the grid refetches exactly once");
    assert_eq!(state.states[1].query_filters(SecKind::Show),
        [("parentId".to_string(), "folder-rk".to_string())],
        "inside a folder the listing names its PARENT: a `type=` would exclude the folder rows \
         themselves, which is what flattened the library in the first place");
    assert!(view.letters().is_empty(),
        "the letter counts that counted the library are not this folder's offsets");
}

/// …and leaving it restores the library's OWN listing — type filter and all — because the folder
/// was the query, not the place.
#[test]
fn leaving_a_folder_restores_the_librarys_own_listing() {
    let _guard = nj_base::testlock::serial();
    let mut state = tv_at_its_root();
    assert!(open(&mut state, 1, &["outer", "inner"]));
    assert_eq!(state.listing_snapshot().view().folder(),
        ["outer".to_string(), "inner".to_string()]);
    let before = state.query_gen();
    assert!(open(&mut state, 1, &["outer"]), "BACK from the innermost folder");
    assert_eq!(state.listing_snapshot().view().folder(), ["outer".to_string()]);
    assert_eq!(state.query_gen(), before.wrapping_add(1));
    let before = state.query_gen();
    assert!(open(&mut state, 1, &[]), "BACK out of the last folder");
    let view = state.listing_snapshot();
    assert!(view.view().folder().is_empty(), "the library's own level");
    assert_eq!(state.query_gen(), before.wrapping_add(1));
    assert_eq!(state.states[1].query_filters(SecKind::Show),
        [("type".to_string(), "2".to_string())],
        "and the library's own request is what it always was");
}

/// **The folder the reader is already in is not a new query.** A press that arrives twice (a
/// double-tap, a replayed landing) must not clear the grid and refetch it; this is `set_unwatched`'s
/// own rule for a value that did not change.
#[test]
fn the_folder_already_open_is_not_a_new_query() {
    let _guard = nj_base::testlock::serial();
    let mut state = tv_at_its_root();
    assert!(open(&mut state, 1, &["folder-rk"]));
    let before = state.query_gen();
    assert!(open(&mut state, 1, &["folder-rk"]), "accepted");
    assert_eq!(state.query_gen(), before, "…and quiet");
}

/// **A folder lists unfiltered, and remembers the filter for the level it came from.** The
/// Unwatched switch and the genre name one metadata type's articles — a folder's children include
/// the folders themselves — so neither is applied inside one (`ListingView::unwatched` reports what
/// is APPLIED, as it already does for collections), and leaving the folder finds the switch exactly
/// where it was left.
#[test]
fn a_folder_lists_unfiltered_and_keeps_the_librarys_switch() {
    let _guard = nj_base::testlock::serial();
    let mut state = tv_at_its_root();
    assert!(commit(&mut state, 1, false, Some(QueryEdit::Unwatched(true))));
    assert_eq!(state.states[1].query_filters(SecKind::Show),
        [("type".to_string(), "2".to_string()), ("unwatchedLeaves".to_string(), "1".to_string())],
        "the library's own listing applies it (`unwatchedLeaves` on a show library)");
    assert!(open(&mut state, 1, &["folder-rk"]));
    assert_eq!(state.states[1].query_filters(SecKind::Show),
        [("parentId".to_string(), "folder-rk".to_string())],
        "…and the folder does not");
    let view = state.listing_snapshot();
    assert!(!view.view().unwatched(), "the read-out names only what is APPLIED");
    assert!(open(&mut state, 1, &[]));
    assert_eq!(state.states[1].query_filters(SecKind::Show),
        [("type".to_string(), "2".to_string()), ("unwatchedLeaves".to_string(), "1".to_string())],
        "the switch is kept for the level it belongs to");
    assert!(state.listing_snapshot().view().unwatched());
}

/// PRESERVE: the type menu's own listing is not a folder. A `LibraryType` change is still exactly
/// the flat, typed requery it was — and choosing one from INSIDE a folder leaves it, because the
/// TYPE menu names the library's own listing and a folder holds none of it.
#[test]
fn a_type_change_is_still_the_flat_typed_listing() {
    let _guard = nj_base::testlock::serial();
    let mut state = tv_at_its_root();
    assert!(open(&mut state, 1, &["folder-rk"]));
    assert!(commit(&mut state, 1, false, Some(QueryEdit::LibraryType(LibraryType::Episodes))));
    assert!(state.listing_snapshot().view().folder().is_empty(),
        "the TYPE menu is the library's own level, so choosing one returns to it");
    assert_eq!(state.states[1].query_filters(SecKind::Show),
        [("type".to_string(), "4".to_string())]);
}

/// PRESERVE: the Unwatched switch is kept across a drill-in AND comes back with it — and choosing
/// it from inside a folder returns to the level where it acts, rather than toggling a control that
/// cannot apply there (`query_filters` sends neither filter inside a folder).
#[test]
fn the_unwatched_switch_returns_to_the_level_it_applies_to() {
    let _guard = nj_base::testlock::serial();
    let mut state = tv_at_its_root();
    assert!(open(&mut state, 1, &["folder-rk"]));
    let before = state.query_gen();
    assert!(commit(&mut state, 1, false, Some(QueryEdit::Unwatched(true))));
    assert_eq!(state.query_gen(), before.wrapping_add(1), "it is a refetch");
    assert!(state.listing_snapshot().view().folder().is_empty(), "…of the library's own level");
    assert!(state.listing_snapshot().view().unwatched());
    assert_eq!(state.states[1].query_filters(SecKind::Show),
        [("type".to_string(), "2".to_string()), ("unwatchedLeaves".to_string(), "1".to_string())]);
}
