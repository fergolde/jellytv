//! Application-owned data for the shared bar. Capture before stepping a frame; paint consumes
//! borrowed strings and never opens the session file or polls the Browse vocabulary.

use crate::screens::registry::HomeTab;
use crate::ui::containers::tabs::StripMember;
use crate::ui::dispatch::STRIP_BASE;
use nj_machine::machine::{FocusKey, Measure};
use crate::ui::widgets::{self, ChromeRead, ProfileChipRead, TabLabels, TopFocus};
use crate::stores::browse::{DirectoryView, StripTab, TabLibrary};

// PENDING(v0.13.0 integration): upstream v0.13.0 published a Playlists and a Live TV pill
// between the last library and Search, and the fork's strip does not. `playlist_server`,
// `note_live_tv` and `live_server` stay because Home's On Now shelf and the Playlists/Live TV
// pages still read them, but the bar no longer offers either destination: re-adding them is a
// product decision (they need a `StripTab` door the pills projection does not have).
/// The shared strip's destinations — **one pill per LIBRARY** (spec `bibliotecas-carpetas-pills`,
/// S1/S5), plus the two fixed doors and the profile chip.
///
/// The projection's own name for them is [`StripTab`]; this alias is the app's, so a press decoded
/// by a page and a key published by the bar cannot drift into two vocabularies.
pub(crate) use crate::stores::browse::StripTab as Pill;

/// The destination strip position `i` names, `Home` for an offset the current strip does not
/// publish — a pointer may name the last presented map after favourites changed, and the one fixed
/// destination is the safe place to land.
pub(crate) fn pill_at(directory: DirectoryView<'_>, i: usize) -> Pill {
    directory.strip().at(i).unwrap_or(Pill::Home)
}

/// The strip position of a destination, or `None` when the current strip does not publish it.
pub(crate) fn pill_of(directory: DirectoryView<'_>, pill: Pill) -> Option<usize> {
    directory.strip().of(pill)
}

#[derive(Default)]
pub(crate) struct ChromeSnapshot {
    tabs_generation: Option<u32>,
    binding: Option<(u32, u32)>,
    playlist_server: Option<crate::catalog::ServerId>,
    /// The current server's Home has an On Now shelf, so it has Live TV ([`Self::note_live_tv`]).
    live_tv: bool,
    profile_generation: Option<u32>,
    session_watch: crate::catalog::session::VisibleSessionWatch,
    labels: Vec<String>,
    keys: Vec<u32>,
    widths: Vec<f32>,
    /// The libraries the published pills name, in strip order — the identity half of [`keys`], so
    /// the capsule can be asked for "the pill of THIS library" after the bar was captured.
    libraries: Vec<TabLibrary>,
    /// The profile chip's key: the first offset past the last door.
    chip: u32,
    thumb: String,
    initial: std::ffi::CString,
    name: std::ffi::CString,
    name_w: f32,
}

impl ChromeSnapshot {
    pub(crate) fn refresh(&mut self, measure: &dyn Measure, directory: DirectoryView<'_>) {
        self.refresh_with_profile(measure, directory, None);
    }

    pub(crate) fn refresh_with_profile(&mut self, measure: &dyn Measure, directory: DirectoryView<'_>,
        captured: Option<(&crate::catalog::session::CurrentProfile, &crate::catalog::session::Session)>) {
        // A replay publishes its own captured Plex session. Only an authenticated, current
        // Jellyfin server can supply this destination. Recheck on a new slot, token or profile.
        let client = if captured.is_none() { crate::catalog::client_opt() } else { None };
        let binding = client.map(|c| (c.instance_gen(), c.token_gen()));
        if self.binding != binding {
            self.playlist_server = client.filter(|c| c.jf().is_some() && crate::jf::store::current()
                .is_some_and(|u| u.server == c.origin().server_url() && !u.token.is_empty() && u.token == c.current_token()))
                .map(|c| c.id());
            self.binding = binding;
        }
        let generation = directory.tabs_gen();
        if self.tabs_generation != Some(generation) {
            // **One pill per favourite LIBRARY, keyed by its offset in the strip and labelled with
            // its OWN title** (spec S1/S5). The keys come from the projection's doors rather than
            // from arithmetic repeated here, so the bar and the three screens that decode a press
            // (`screens::{home,library,search}`) cannot disagree about what offset 3 names.
            self.labels.clear();
            self.keys.clear();
            self.libraries.clear();
            for door in directory.strip().doors() {
                let label = match door.tab {
                    StripTab::Home => nj_platform::i18n::msg::browse_chrome_home().to_string(),
                    StripTab::Library(library) => {
                        self.libraries.push(library);
                        directory.tab_library_title(library).unwrap_or_default().to_string()
                    }
                    // The Search pill is an ICON: its label is the empty string, and its width is
                    // the square mark's own air (`nothing_to_measure`).
                    StripTab::Search => String::new(),
                    // …and the chip is never a door: it wears its own key below.
                    StripTab::Account => continue,
                };
                self.keys.push(STRIP_BASE + door.offset as u32);
                self.labels.push(label);
            }
            self.chip = STRIP_BASE + directory.strip().chip() as u32;
            self.widths = widgets::tab_widths(&self.labels, measure);
            self.tabs_generation = Some(generation);
        }
        let generation = captured.map_or_else(crate::catalog::session::current_gen, |(profile, _)| profile.generation);
        let session_changed = captured.is_none() && self.session_watch.changed();
        if self.profile_generation != Some(generation) || session_changed {
            let current = captured.map_or_else(crate::catalog::session::current, |(profile, _)| profile.user.clone());
            let account = if let Some((_, saved)) = captured { saved.account(current.as_ref()) }
                else { crate::catalog::session::peek().account(current.as_ref()) };
            // A Jellyfin user has no Plex profile thumb; their own picture stands in its place.
            self.thumb = current.map(|user| user.thumb).filter(|thumb| !thumb.is_empty())
                .or_else(|| crate::jf::store::current().map(|user| user.image()))
                .unwrap_or_default();
            let label = crate::screens::account_menu::chip_label(&account);
            let initial = account.name.as_deref().and_then(|name| name.chars().next())
                .map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            (self.initial, self.name, self.name_w) =
                widgets::profile_chip_text(&label, &initial, measure);
            self.profile_generation = Some(generation);
        }
    }

    pub(crate) fn playlist_server(&self) -> Option<crate::catalog::ServerId> { self.playlist_server }

    /// Whether the current server has Live TV, as Home's On Now shelf shows it. Read at the next
    /// refresh, which then offers or withdraws the Live TV pill.
    pub(crate) fn note_live_tv(&mut self, on: bool) { self.live_tv = on; }

    /// The server the Live TV tab reads, while it offers one.
    pub(crate) fn live_server(&self) -> Option<crate::catalog::ServerId> {
        self.playlist_server.filter(|_| self.live_tv)
    }

    pub(crate) fn destination(&self, index: usize) -> HomeTab {
        self.keys.get(index).copied().and_then(HomeTab::from_strip_elem).unwrap_or(HomeTab::Home)
    }

    pub(crate) fn labels(&self) -> TabLabels<'_> {
        TabLabels { generation: self.tabs_generation.unwrap_or(0), labels: &self.labels }
    }

    /// The tab POSITION that reads as selected for `library`, or `None` when the current strip
    /// does not publish it (the profile's favourites changed under a captured map).
    pub(crate) fn library_selection(&self, library: TabLibrary) -> Option<u32> {
        self.libraries.iter().position(|candidate| *candidate == library).map(|tab| tab as u32 + 1)
    }

    /// The tab POSITION of the Search pill, which is always the last DOOR.
    pub(crate) fn search_selection(&self) -> Option<u32> {
        (self.keys.len() > 1).then(|| (self.keys.len() - 1) as u32)
    }

    /// The Search pill's strip key, as a strip fallback seat.
    pub(crate) fn search_key(&self) -> u32 {
        STRIP_BASE + self.keys.len().saturating_sub(1) as u32
    }

    pub(crate) fn profile(&self) -> ProfileChipRead<'_> {
        // The avatar is drawn against the BROWSED server, which is read where the chrome is
        // published: the library does not ask which server is current.
        ProfileChipRead { src: crate::catalog::current_server().raw(), thumb: &self.thumb,
            initial: &self.initial, name: &self.name, name_w: self.name_w }
    }

    pub(crate) fn read(&self, chip_expand: f32) -> ChromeRead<'_> {
        ChromeRead { profile: self.profile(), labels: self.labels(), chip_expand }
    }

    pub(crate) fn focus(&self, focus: Option<FocusKey<u32>>) -> TopFocus {
        match focus.map(|focus| focus.elem) {
            Some(key) if key == self.chip => TopFocus::Chip,
            Some(key) => self.keys.iter().position(|&id| id == key).map(TopFocus::Pill).unwrap_or(TopFocus::Away),
            None => TopFocus::Away,
        }
    }

    /// `scroll` is the shared strip's current offset (`StripRender::scroll_pos`, owned by
    /// `app::bridge::Bridge`) — a parameter because this snapshot holds no `StripRender` of its
    /// own; the `Bridge` methods that call this are the one place both live.
    pub(crate) fn members(&self, selected: i32, focus: Option<FocusKey<u32>>, scroll: f32, out: &mut Vec<StripMember<u32>>) {
        out.clear();
        out.push(StripMember::new(self.chip, widgets::CHIP_FRAME));
        widgets::tab_members(&self.widths, &self.keys, selected, self.focus(focus), scroll, out);
    }

    #[cfg(test)]
    pub(crate) fn seed_for_test(&mut self, name: &str, initial: &str, labels: &[&str], measure: &dyn Measure) {
        self.tabs_generation = Some(1);
        self.labels = labels.iter().map(|s| (*s).to_owned()).collect();
        self.keys = (0..self.labels.len()).map(|i| STRIP_BASE + i as u32).collect();
        self.libraries.clear();
        self.chip = STRIP_BASE + self.labels.len() as u32;
        self.widths = widgets::tab_widths(&self.labels, measure);
        self.profile_generation = Some(1);
        self.thumb.clear();
        (self.initial, self.name, self.name_w) =
            widgets::profile_chip_text(name, initial, measure);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::browse::{DirectorySnapshot, SecKind, SectionView, SrcRow};
    use nj_machine::machine::EntryId;

    fn directory(kinds: &[SecKind]) -> DirectorySnapshot {
        DirectorySnapshot::fixture(7, 0, kinds.iter().enumerate().map(|(i, &kind)| SectionView {
            sid: Some(crate::catalog::ServerId::from_raw((i / 2) as u16)),
            key: i as i64 + 1,
            kind,
            row: SrcRow { section: i, title: format!("Library {i}"), pinned: true,
                ..Default::default() },
        }).collect())
    }

    #[test]
    fn session_refresh_rebuilds_the_profile_chip_without_a_profile_switch() {
        let _serial = nj_base::testlock::serial();
        let _session = crate::catalog::session::TempSession::new("chrome-session-refresh");
        let mut snapshot = ChromeSnapshot::default();
        let directory = directory(&[]);
        crate::catalog::session::install_transient_for_test(true);
        snapshot.refresh(&crate::ui::fixture::FixtureMeasure, directory.view());
        assert_eq!(snapshot.name.to_str().unwrap(), "Sign in");
        crate::catalog::session::save(&crate::catalog::session::Session {
            client_id: "synthetic-client".into(), account_token: "synthetic-token".into(),
            home_users: vec![crate::catalog::session::HomeUserRef {
                title: "Synthetic owner".into(), admin: true, ..Default::default()
            }], ..Default::default()
        });
        snapshot.refresh(&crate::ui::fixture::FixtureMeasure, directory.view());
        assert_eq!(snapshot.name.to_str().unwrap(), "Synthetic owner");
    }

    #[test]
    fn published_bar_focus_uses_destination_identity_not_position() {
        let snapshot = ChromeSnapshot { labels: vec!["Home".into(), "TV Shows".into(), String::new()],
            keys: vec![STRIP_BASE, STRIP_BASE + 1, STRIP_BASE + 2], chip: STRIP_BASE + 3,
            ..Default::default() };
        let at = |id| Some(FocusKey { entry: EntryId(1), elem: STRIP_BASE + id });
        assert_eq!(snapshot.focus(at(1)), TopFocus::Pill(1));
        assert_eq!(snapshot.focus(at(2)), TopFocus::Pill(2));
        assert_eq!(snapshot.focus(at(3)), TopFocus::Chip);
        assert_eq!(snapshot.focus(at(4)), TopFocus::Away,
            "nothing past the chip is a pill");
        for elem in [0, 5] {
            assert_eq!(snapshot.focus(Some(FocusKey { entry: EntryId(1), elem })), TopFocus::Away);
        }
    }

    /// **Four libraries on two servers publish FOUR library pills** — the owner's own case, and
    /// the reversal of the type projection (spec `bibliotecas-carpetas-pills`, S1/S5): two movie
    /// libraries and two show libraries used to collapse into one "Movies" and one "TV Shows"
    /// pill, which is why "en el menu principal superior no nos aparecen todas las bibliotecas
    /// solamente series y peliculas".
    ///
    /// It also pins the LAYOUT every press decoder shares: `Home=+0`, `library i=+1+i`,
    /// `Search=+N+1`, `chip=+N+2` — with N taken from the favourite set, not from a constant.
    #[test]
    fn every_favourite_library_publishes_its_own_pill_and_the_strip_is_renumbered() {
        let directory = directory(&[SecKind::Movie, SecKind::Show, SecKind::Movie, SecKind::Show]);
        let mut snapshot = ChromeSnapshot {
            profile_generation: Some(crate::catalog::session::current_gen()), ..Default::default()
        };
        snapshot.refresh(&crate::ui::fixture::FixtureMeasure, directory.view());
        assert_eq!(snapshot.keys, vec![
            STRIP_BASE, STRIP_BASE + 1, STRIP_BASE + 2, STRIP_BASE + 3, STRIP_BASE + 4,
            STRIP_BASE + 5,
        ], "Home + four library pills + Search");
        assert_eq!(&snapshot.labels[..5],
            &["Home", "Library 0", "Library 1", "Library 2", "Library 3"],
            "each pill wears its own library's title, never a type's name");
        assert_eq!(snapshot.labels[5], "", "the Search pill is an icon");
        assert_eq!(snapshot.chip, STRIP_BASE + 6, "chip=+N+2");
        let mut members = Vec::new();
        snapshot.members(0, None, 0.0, &mut members);
        assert_eq!(members.iter().map(|member| member.elem).collect::<Vec<_>>(), vec![
            STRIP_BASE + 6, STRIP_BASE, STRIP_BASE + 1, STRIP_BASE + 2, STRIP_BASE + 3,
            STRIP_BASE + 4, STRIP_BASE + 5,
        ], "the chip is published first and sits one past Search");

        // A capsule question is answered by IDENTITY, and the position it answers with is the
        // tab row's (0 = Home), which is what `members` indexes.
        let view = directory.view();
        let third = view.tab_library(2).expect("a third favourite library");
        assert_eq!(snapshot.library_selection(third), Some(3));
        assert_eq!(snapshot.library_selection((crate::catalog::ServerId::from_raw(9), 9)), None,
            "a library the captured strip no longer carries borrows no other pill");
        assert_eq!(snapshot.search_selection(), Some(5));

        // …and the app's press/seat arithmetic is the projection's, both directions.
        assert_eq!(pill_at(directory.view(), 3), Pill::Library(third));
        assert_eq!(pill_of(directory.view(), Pill::Library(third)), Some(3));
        assert_eq!(pill_at(directory.view(), 5), Pill::Search);
        assert_eq!(pill_at(directory.view(), 6), Pill::Account);
        assert_eq!(pill_at(directory.view(), 7), Pill::Home,
            "an offset the strip does not publish lands on the one fixed destination");
        assert_eq!(directory.view().strip().chip() + 1, 7, "four libraries, Home, Search, chip");
    }

    /// **PRESERVE: the switch still governs the strip, and the layout still renumbers.** A library
    /// the favourite switch left off draws no pill, so Search moves down one, and the capsule
    /// question for a switched-off library has no answer (never another library's position).
    #[test]
    fn switching_a_library_off_takes_its_pill_and_renumbers_the_rest() {
        let one = crate::catalog::ServerId::from_raw(0);
        let two = crate::catalog::ServerId::from_raw(1);
        let section = |sid, key: i64, title: &str, pinned: bool| SectionView {
            sid: Some(sid), key, kind: SecKind::Movie,
            row: SrcRow { section: key as usize, title: title.into(), pinned, ..Default::default() },
        };
        let mut on = DirectorySnapshot::fixture(3, 0, vec![
            section(one, 1, "Movies", true), section(two, 1, "Ana's films", true)]);
        let mut snapshot = ChromeSnapshot {
            profile_generation: Some(crate::catalog::session::current_gen()), ..Default::default()
        };
        snapshot.refresh(&crate::ui::fixture::FixtureMeasure, on.view());
        assert_eq!(snapshot.keys, vec![STRIP_BASE, STRIP_BASE + 1, STRIP_BASE + 2, STRIP_BASE + 3]);
        assert_eq!(snapshot.chip, STRIP_BASE + 4);
        assert_eq!(snapshot.library_selection((two, 1)), Some(2));

        on = DirectorySnapshot::fixture(4, 0, vec![
            section(one, 1, "Movies", true), section(two, 1, "Ana's films", false)]).with_tabs_gen(2);
        snapshot.refresh(&crate::ui::fixture::FixtureMeasure, on.view());
        assert_eq!(snapshot.keys, vec![STRIP_BASE, STRIP_BASE + 1, STRIP_BASE + 2],
            "one library left: Home, its pill, Search — and the chip one past it");
        assert_eq!(snapshot.chip, STRIP_BASE + 3);
        assert_eq!(snapshot.library_selection((two, 1)), None,
            "the switched-off library is not a destination any more");
        assert_eq!(pill_at(on.view(), 2), Pill::Search);
    }

    #[test]
    fn the_playlists_tab_tracks_the_signed_in_server_across_a_server_change() {
        let _serial = nj_base::testlock::serial();
        let _session = crate::catalog::session::TempSession::new("playlist-tab");
        crate::catalog::reset_servers_for_test();
        let jf = crate::catalog::register_for_test("playlist-jellyfin", "127.0.0.1", 8096, "synthetic-token", "fixture");
        let plex = crate::catalog::register_for_test("playlist-plex", "127.0.0.1", 32400, "fixture-token", "fixture");
        let origin = crate::catalog::client_for(jf).unwrap().origin();
        crate::jf::seat::register_with(origin, Default::default());
        let _signin = crate::jf::preferences::LiveSignInForTest::new(&origin.server_url(), "viewer");
        let mut snapshot = ChromeSnapshot::default();
        let directory = directory(&[]);
        let measure = crate::ui::fixture::FixtureMeasure;
        for (sid, available) in [(jf, true), (plex, false), (jf, true)] {
            assert!(crate::catalog::set_current(sid));
            snapshot.refresh(&measure, directory.view());
            assert_eq!(snapshot.playlist_server(), available.then_some(jf));
        }
        crate::jf::seat::forget(origin);
        crate::catalog::reset_servers_for_test();
    }

    #[test]
    fn chrome_production_reads_only_its_retained_directory() {
        let src = include_str!("chrome.rs");
        let production = src.split("#[cfg(test)]").next().unwrap();
        assert!(!production.contains("crate::browse::"),
            "Chrome must read only its retained Browse directory");
    }

    #[test]
    fn shared_widgets_read_no_live_application_vocabulary() {
        let src = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui/widgets.rs"),
        ).expect("read widgets.rs");
        let live = src.lines().filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>().join("\n");
        for forbidden in ["crate::browse::", "crate::catalog::session::", "crate::screens::"] {
            assert!(!live.contains(forbidden),
                "shared widgets must consume captured app projections, found {forbidden}");
        }
    }
}
