//! Library strip profile navigation and armed pill identity.

use super::*;
#[allow(unused_imports)]
use super::test_support::*;
use super::test_support::{frame};

#[test]
fn library_strip_profile_navigation_and_armed_pill_use_the_actual_engine_identity() {
    let _guard = nj_base::testlock::serial();
    struct Cleanup;
    impl Drop for Cleanup {
        fn drop(&mut self) {
            crate::catalog::reset_servers_for_test();
        }
    }
    let _cleanup = Cleanup;
    let session = crate::catalog::session::TempSession::new("library-strip-navigation");
    session.watching("u-library-strip-navigation");
    crate::catalog::reset_servers_for_test();
    let own = crate::catalog::register_for_test("strip-own", "127.0.0.1", 9, "synthetic", "fixture");
    let shared =
        crate::catalog::register_for_test("strip-shared", "127.0.0.1", 10, "synthetic", "fixture");
    crate::catalog::set_current(own);
    let mut d = Dispatcher::<AppHost>::new();
    let mut rig = Bridge::for_test(|| 0);
    rig.stores.browse.borrow_mut().seed_registered_table_for_test([own, shared]);
    rig.refresh_browse_directory();
    rig.browse_run(crate::stores::browse::BrowseCmd::SetCur(0));
    rig.stores.browse.borrow_mut().seed_items_for_test(12);
    for i in 0..80 {
        frame(&mut d, &mut rig, AppArg::Library, tick(i), vec![]);
    }
    let entry = d.nav.top_page().unwrap().id;
    let instance = d.nav.top_page().unwrap().inst.as_ref().unwrap().id;
    let base = crate::ui::dispatch::STRIP_BASE;
    assert_eq!(
        d.nav
            .tabs
            .strip
            .iter()
            .map(|member| member.elem)
            .collect::<Vec<_>>(),
        vec![base + 4, base, base + 1, base + 2, base + 3]
    );
    let seat = |d: &mut Dispatcher<AppHost>, elem| {
        d.emit(
            MachineId::Nav,
            Fx::Deliver(
                MachineId::Instance(instance),
                Delivery::Screen(ScreenEvent::Enter(crate::ui::screen::Enter::Fresh {
                    focus: crate::ui::screen::FocusTarget::Elem(FocusKey { entry, elem }),
                })),
            ),
        );
    };
    seat(&mut d, base);
    frame(&mut d, &mut rig, AppArg::Library, tick(80), vec![]);
    for i in 81..86 {
        frame(
            &mut d,
            &mut rig,
            AppArg::Library,
            tick(i),
            script_key(Key::Left, tick(i)),
        );
        assert_eq!(
            d.focus(),
            Some(FocusKey {
                entry,
                elem: base + 4
            }),
            "the profile chip is the left end, not a wrapping stop"
        );
    }
    assert!(
        content_probe(&d, &rig).contains("pill=-1"),
        "the profile chip is not a remembered pill"
    );
    frame(
        &mut d,
        &mut rig,
        AppArg::Library,
        tick(86),
        script_key(Key::Right, tick(86)),
    );
    assert_eq!(d.focus(), Some(FocusKey { entry, elem: base }));
    frame(
        &mut d,
        &mut rig,
        AppArg::Library,
        tick(87),
        script_key(Key::Down, tick(87)),
    );
    let from_home = d.focus();
    assert!(
        from_home.is_some_and(|key| key.elem < base),
        "DOWN genuinely left the strip"
    );
    seat(&mut d, base + 4);
    frame(&mut d, &mut rig, AppArg::Library, tick(88), vec![]);
    frame(
        &mut d,
        &mut rig,
        AppArg::Library,
        tick(89),
        script_key(Key::Down, tick(89)),
    );
    assert_eq!(
        d.focus(),
        from_home,
        "profile and pills enter the same remembered document group"
    );
    assert!(content_probe(&d, &rig).contains("pill=-1"));

    let search = FocusKey {
        entry,
        elem: base + 3,
    };
    seat(&mut d, search.elem);
    frame(&mut d, &mut rig, AppArg::Library, tick(90), vec![]);
    assert_eq!(d.focus(), Some(search));
    assert_eq!(
        d.nav
            .tabs
            .strip
            .iter()
            .position(|member| member.elem == search.elem),
        Some(4),
        "Search's displayed slot is not its stable control identity"
    );
    rig.take_library_reqs();
    let key = |edge, i| {
        vec![InputEvent {
            at: tick(i),
            source: Source::Script,
            kind: InputKind::Key {
                key: Key::Ok,
                sym: 0,
                wcode: 0,
                edge,
                at_edge: false,
            },
        }]
    };
    frame(
        &mut d,
        &mut rig,
        AppArg::Library,
        tick(91),
        key(Edge::Down, 91),
    );
    assert!(d.input.press.is_live());
    assert_eq!(d.input.arm.as_ref().map(|arm| arm.key), Some(search));
    for i in 92..95 {
        frame(&mut d, &mut rig, AppArg::Library, tick(i), vec![]);
    }
    assert!(!rig
        .take_library_reqs()
        .iter()
        .any(|(_, req, _)| matches!(req, LibraryReq::Tab(_))));
    frame(
        &mut d,
        &mut rig,
        AppArg::Library,
        tick(95),
        key(Edge::Up, 95),
    );
    for i in 96..130 {
        frame(&mut d, &mut rig, AppArg::Library, tick(i), vec![]);
    }
    let requests = rig.take_library_reqs();
    let tabs: Vec<_> = requests
        .iter()
        .filter_map(|(_, req, ret)| match req {
            LibraryReq::Tab(tab) => Some((*tab, ret.focus)),
            _ => None,
        })
        .collect();
    assert_eq!(
        tabs,
        vec![(crate::screens::registry::HomeTab::Search, Some(search))],
        "the emitted route and captured return focus name the armed pill, not display slot 4"
    );

    let id = rig.listing.view().id().unwrap();
    d.nav.next_style = crate::ui::containers::modal::Style::Compact;
    d.request(
        MachineId::Nav,
        NavOp::Present(AppArg::LibraryMenu(
            crate::screens::registry::LibraryMenuArg {
                host: instance,
                kind: crate::screens::registry::LibraryMenuKind::Filter,
                anchor: [0; 4],
                target: crate::stores::browse::SectionAddress {
                    epoch: id.epoch,
                    sid: id.sid,
                    section: id.section,
                },
            },
        )),
    );
    for i in 130..160 {
        frame(&mut d, &mut rig, AppArg::Library, tick(i), vec![]);
    }
    assert_ne!(d.focus().unwrap().entry, entry);
    assert_eq!(
        d.input.engine.current(InputOwner::Entry(entry)),
        Some(search)
    );
    let probe = content_probe(&d, &rig);
    assert!(
        probe.contains("pill=-1") && probe.contains("menu=1"),
        "a modal owns focus even though the covered Library remembers Search: {probe}"
    );
}

/// **A library pill pressed on the Library page is a TELEPORT inside that page** — the same
/// transfer the *Library · name ⌄* row performs (spec `bibliotecas-carpetas-pills`, S1/S5).
///
/// Two movie-shaped libraries make this the case the type projection gets wrong: the fixture's
/// Documentaries library is `SecKind::Movie` off the wire exactly like Movies, so a press decoded
/// as a TYPE would either open Movies or, worse, look like the library already showing and do
/// nothing. What is graded: the screen emits `LibraryReq::Library` for the LIBRARY it drew, and
/// the app's own door for that request (`nav_library` + the queued `LibraryCmd::EnterLibrary`)
/// moves the page's section WITHOUT remounting it — one entry, one instance, a new library.
#[test]
fn a_library_pill_pressed_on_the_library_page_is_a_teleport_not_a_page_swap() {
    let _guard = nj_base::testlock::serial();
    let session = crate::catalog::session::TempSession::new("library-pill-teleport");
    session.watching("synthetic-library-pill-teleport");
    crate::catalog::reset_servers_for_test();
    struct Cleanup;
    impl Drop for Cleanup {
        fn drop(&mut self) { crate::catalog::reset_servers_for_test(); }
    }
    let _cleanup = Cleanup;
    let own = crate::catalog::register_for_test("library-pill-own", "127.0.0.1", 11, "synthetic", "fixture");
    let shared = crate::catalog::register_for_test("library-pill-shared", "127.0.0.1", 12, "synthetic", "fixture");
    crate::catalog::set_current(own);
    let mut d = Dispatcher::<AppHost>::new();
    let mut rig = Bridge::for_test(|| 0);
    rig.stores.browse.borrow_mut().seed_registered_table_for_test([own, shared]);
    {
        let mut browse = rig.stores.browse.borrow_mut();
        browse.append_section_for_test(0, 3, "Documentaries", crate::stores::browse::SecKind::Movie);
        browse.set_pinned_for_test(4, true);
        browse.seed_items_for_test(12);
        // A section reveal waits on the document above its grid, so the fade that carries the
        // transaction to its floor wants an answer for every library the strip publishes.
        for section in 0..5 { browse.seed_shelves_for_test(section, &[], 3); }
    }
    rig.refresh_browse_directory();
    for i in 0..80 {
        frame(&mut d, &mut rig, AppArg::Library, tick(i), vec![]);
    }
    let entry = d.nav.top_page().unwrap().id;
    let instance = d.nav.top_page().unwrap().inst.as_ref().unwrap().id;
    let depth = d.nav.tabs.stack.depth();

    // PREMISE: the page shows the type's preferred library and NOT the one about to be pressed.
    let view = rig.directory.view();
    let pressed = view.tab_library(2).expect("a third favourite library");
    assert_eq!(view.tab_library_title(pressed), Some("Documentaries"));
    let pressed_section = view
        .sections()
        .iter()
        .position(|section| (section.sid, section.key) == (Some(pressed.0), pressed.1))
        .expect("the pill's library is a section");
    assert_eq!(rig.directory.view().current(), Some(0),
        "premise: the page starts on Movies, the movie type's preferred library");
    assert_ne!(pressed_section, 0, "premise: the pressed library is a different one");
    let offset = crate::app::chrome::pill_of(view, crate::app::chrome::Pill::Library(pressed))
        .expect("the pressed library wears a pill");
    let elem = crate::ui::dispatch::STRIP_BASE + offset as u32;

    // **The press as the dispatcher delivers it to a BARE control**: an `Activate` for the pill.
    let entry_of_focus = d.nav.top_page().unwrap().id;
    d.set_focus_in(Some(FocusKey { entry: entry_of_focus, elem }), Some(crate::ui::containers::tabs::STRIP));
    frame(&mut d, &mut rig, AppArg::Library, tick(80), vec![]);
    d.emit(
        MachineId::Nav,
        Fx::Deliver(
            MachineId::Instance(instance),
            Delivery::Screen(ScreenEvent::Activate(elem)),
        ),
    );
    for i in 81..85 {
        frame(&mut d, &mut rig, AppArg::Library, tick(i), vec![]);
    }
    let named: Vec<(crate::catalog::ServerId, i64)> = rig.take_library_reqs().into_iter()
        .filter_map(|(_, req, _)| match req {
            LibraryReq::Library { sid, key } => Some((sid, key)),
            _ => None,
        })
        .collect();
    assert_eq!(named, vec![pressed], "the press names the library it drew");

    // …and the app's own door for that request teleports the page rather than replacing it.
    super::nav_library(&mut d, &mut rig, pressed, None);
    for i in 85..180 {
        frame(&mut d, &mut rig, AppArg::Library, tick(i), vec![]);
    }
    assert_eq!(d.nav.top_page().unwrap().id, entry, "the page is the SAME entry");
    assert_eq!(d.nav.instance_of(entry), Some(instance), "and the same instance");
    assert_eq!(d.nav.tabs.stack.depth(), depth, "a teleport never stacks a second page");
    assert_eq!(rig.directory.view().current(), Some(pressed_section),
        "the page is now showing the pressed library");
}
