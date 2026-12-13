// **Drill-in at the press** — spec `bibliotecas-carpetas-pills` S2/S4: "cuando ... selecciono
// documentales lo trata como una carpeta, luego tengo varias carpetas o videos sueltos; si hay
// carpetas me la vuelve a abrir y puedo seleccionar los videos".
//
// The store half (`browse::browse_drill_in_tests`) grades the query; the api half pins the URL.
// This module grades what the LIBRARY PAGE does with a row that is a folder: OK opens it, a hold
// opens no card menu (a folder has nothing to play, rate or mark), and BACK leaves the folder it is
// in instead of leaving the page — the one navigation a directory listing needs that a flat grid
// never did.
//
// Why `//` and not `//!`: this file is `include!`d inside `mod drill_in_tests`, where an inner doc
// comment would sit after the module's `{` (the sibling `*_tests.rs` files are included the same
// way).

use super::*;
use crate::stores::browse::QueryEdit;

fn folder_row(rk: &str, title: &str) -> crate::catalog_fetch::PmsMovie {
    crate::catalog_fetch::PmsMovie {
        sid: crate::catalog::ServerId::from_raw(0),
        rk: rk.into(),
        title: title.into(),
        kind: crate::catalog_fetch::jf_row::KIND_FOLDER,
        child_count: 7,
        ..Default::default()
    }
}

fn video_row(rk: &str, title: &str) -> crate::catalog_fetch::PmsMovie {
    crate::catalog_fetch::PmsMovie {
        sid: crate::catalog::ServerId::from_raw(0),
        rk: rk.into(),
        title: title.into(),
        ..Default::default()
    }
}

/// A library page listing a DIRECTORY: `rows` are its cells and `path` is the folder it is inside
/// (`[]` is the library's own level).
fn directory_fixture(path: &[&str], rows: Vec<crate::catalog_fetch::PmsMovie>) -> Fixture {
    let mut fixture = Fixture::new();
    fixture.listing = fixture.listing
        .with_total(rows.len())
        .with_page(0, rows)
        .with_folder(path.iter().map(|s| (*s).to_string()).collect());
    fixture
}

fn back() -> ScreenEvent<HostFixture> {
    ScreenEvent::Input(nj_machine::machine::InputEvent {
        at: Tick::default(),
        source: nj_machine::machine::Source::Script,
        kind: InputKind::Key { key: Key::Back, sym: 0, wcode: 0, edge: Edge::Down, at_edge: false },
    })
}

fn activate(page: &mut LibraryScreen, fixture: &Fixture, index: usize) -> Vec<AppFx> {
    let elem = page.pair.detail.elems[index];
    let mut output = Vec::new();
    let mut present = nj_machine::present::Present::new();
    assert_eq!(
        page.activate(elem, false, &fixture.cx(Some(page.key(elem))),
            &mut Effects::new(&mut output, MachineId::Instance(InstanceId(19)), &mut present)),
        Handled::Yes,
    );
    output.into_iter().filter_map(|effect| match effect.fx {
        Fx::App(app) => Some(app),
        _ => None,
    }).collect()
}

/// **OK on a folder row opens the folder** — and the commit it stages names the folder as the
/// listing's own query, so the transfer is the same fade a Unwatched toggle goes through.
#[test]
fn ok_on_a_folder_row_opens_the_folder_and_never_a_page() {
    let _guard = nj_base::testlock::serial();
    let fixture = directory_fixture(&[], vec![folder_row("500", "Documentaries")]);
    let mut page = fixture.screen();
    page.initial = false;
    let apps = activate(&mut page, &fixture, 0);
    let want = vec!["500".to_string()];
    assert!(matches!(page.pending.grid(), Some((_, GridAction::Folder(path))) if *path == want),
        "OK on a folder stages the drill-in");
    assert!(!apps.iter().any(|app| matches!(app, AppFx::Library(LibraryReq::Detail { .. }))),
        "…and never a detail page: a folder has none");

    let mut output = Vec::new();
    let mut present = nj_machine::present::Present::new();
    page.flush::<HostFixture>(&mut Effects::new(&mut output, MachineId::Instance(InstanceId(19)), &mut present));
    let committed = output.iter().find_map(|effect| match &effect.fx {
        Fx::App(AppFx::Store(StoreId::Browse, StoreCmd::Browse(BrowseCmd::Addressed {
            work: LibraryWork::Commit { query: Some(QueryEdit::Folder(path)), .. }, ..
        }))) => Some(path.clone()),
        _ => None,
    });
    assert_eq!(committed, Some(want.clone()),
        "the fade's commit carries the folder as the QUERY of the same section");
}

/// A folder is opened from AS DEEP AS THE READER IS: the path the row is appended to is the one the
/// listing is already inside, so a nested folder drills in rather than jumping to its own root.
#[test]
fn a_folder_inside_a_folder_drills_in_from_the_path_on_screen() {
    let _guard = nj_base::testlock::serial();
    let fixture = directory_fixture(&["400"], vec![folder_row("500", "Bonus")]);
    let mut page = fixture.screen();
    page.initial = false;
    activate(&mut page, &fixture, 0);
    let want = vec!["400".to_string(), "500".to_string()];
    assert!(matches!(page.pending.grid(), Some((_, GridAction::Folder(path))) if *path == want));
}

/// **A hold on a folder row opens no card menu.** Everything on that menu (play, resume, mark
/// watched, go to item) addresses a page or a playback a folder does not have.
#[test]
fn a_hold_on_a_folder_row_opens_no_card_menu() {
    let _guard = nj_base::testlock::serial();
    let fixture = directory_fixture(&[], vec![folder_row("500", "Documentaries")]);
    let mut page = fixture.screen();
    page.initial = false;
    let elem = page.pair.detail.elems[0];
    let mut output = Vec::new();
    let mut present = nj_machine::present::Present::new();
    page.activate(elem, true, &fixture.cx(Some(page.key(elem))),
        &mut Effects::new(&mut output, MachineId::Instance(InstanceId(19)), &mut present));
    assert!(!output.iter().any(|effect| matches!(&effect.fx,
        Fx::App(AppFx::Library(LibraryReq::ItemMenu { .. })))), "a folder has no actions");
    assert!(matches!(page.pending.grid(), Some((_, GridAction::Folder(_)))),
        "a hold opens it, like OK");
}

/// **BACK leaves the folder, not the page** — one level, from wherever the listing is.
#[test]
fn back_inside_a_folder_leaves_that_folder() {
    let _guard = nj_base::testlock::serial();
    let fixture = directory_fixture(&["400", "500"], vec![folder_row("600", "More")]);
    let mut page = fixture.screen();
    page.grid_fade = Xfade::new();
    page.page_fade = Xfade::new();
    let mut output = Vec::new();
    let mut present = nj_machine::present::Present::new();
    page.step(&back(), &fixture.cx(None),
        &mut Effects::new(&mut output, MachineId::Instance(InstanceId(19)), &mut present));
    let want = vec!["400".to_string()];
    assert!(matches!(page.pending.grid(), Some((_, GridAction::Folder(path))) if *path == want),
        "BACK pops ONE folder");
    assert!(!output.iter().any(|effect| matches!(&effect.fx,
        Fx::App(AppFx::Library(LibraryReq::BackToHome { .. })))),
        "…and does not leave the library");
}

/// PRESERVE: at the library's own level BACK is exactly what it was — it leaves the page.
#[test]
fn back_at_the_library_root_still_leaves_the_page() {
    let _guard = nj_base::testlock::serial();
    let fixture = directory_fixture(&[], vec![video_row("1", "Holiday")]);
    let mut page = fixture.screen();
    page.grid_fade = Xfade::new();
    page.page_fade = Xfade::new();
    let mut output = Vec::new();
    let mut present = nj_machine::present::Present::new();
    page.step(&back(), &fixture.cx(None),
        &mut Effects::new(&mut output, MachineId::Instance(InstanceId(19)), &mut present));
    assert!(output.iter().any(|effect| matches!(&effect.fx,
        Fx::App(AppFx::Library(LibraryReq::BackToHome { .. })))), "the library root's BACK");
    assert!(page.pending.grid().is_none(), "…and no folder transaction");
}

/// PRESERVE: a loose VIDEO inside a folder — "videos sueltos" — still opens its own page, and a
/// plain press on a folder-less grid is untouched by the drill-in.
#[test]
fn a_loose_video_inside_a_folder_still_opens_its_page() {
    let _guard = nj_base::testlock::serial();
    let fixture = directory_fixture(&["400"], vec![
        folder_row("500", "Bonus"),
        video_row("501", "Holiday"),
    ]);
    let mut page = fixture.screen();
    page.initial = false;
    let apps = activate(&mut page, &fixture, 1);
    assert!(apps.iter().any(|app| matches!(app, AppFx::Library(LibraryReq::Detail { rk, .. }) if rk == "501")),
        "a file plays/opens like a film");
}
