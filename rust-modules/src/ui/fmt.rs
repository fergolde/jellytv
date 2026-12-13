//! Tiny shared display formatters — ONE home for the duration/clock strings so the same value
//! can't render differently across screens (the "2 hr 15 min" vs "2h 15m" vs "0 hr 45 min"
//! drift this replaces).

pub(crate) fn converts_on_server() -> &'static str { nj_platform::i18n::msg::core_converts_on_server() }

/// Compact duration for meta lines — "2h 15m" / "45m" (Info card tags, player HUD context).
pub(crate) fn dur_short(ms: i64) -> String {
    let mins = (ms / 60_000).max(0);
    let (h, m) = (mins / 60, mins % 60);
    if h > 0 {
        nj_platform::i18n::msg::core_duration_short_hours(h, m)
    } else {
        nj_platform::i18n::msg::core_duration_short_minutes(m)
    }
}

/// **Seconds-scale duration** — "4.5 s" / "12 s". The two formatters above are minute-scale and
/// round a fifteen-second interval to "0m", which is a read-out saying nothing; this is for the
/// short spans the diagnostics panel reports (an Original shortfall's elapsed time, N13).
///
/// One decimal below ten seconds and none above, because the interesting distinctions are at the
/// bottom of the range — the difference between 2 s and 4.5 s of shortfall is a decision, and the
/// difference between 40 s and 41 s is not.
pub(crate) fn secs_short(ms: i64) -> String {
    let ms = ms.max(0);
    if ms < 10_000 {
        nj_platform::i18n::msg::core_seconds(&nj_platform::i18n::current().decimal(ms / 100, 1))
    } else {
        nj_platform::i18n::msg::core_seconds(&nj_platform::i18n::current().number(ms / 1_000))
    }
}

#[cfg(test)]
#[test]
fn seconds_scale_durations_keep_the_distinctions_that_matter() {
    assert_eq!(secs_short(0), "0.0 s");
    assert_eq!(secs_short(4_500), "4.5 s");
    assert_eq!(secs_short(9_999), "9.9 s");
    assert_eq!(secs_short(12_000), "12 s");
    // Negative is not a duration; it reads as none rather than as a minus sign on screen.
    assert_eq!(secs_short(-1), "0.0 s");
}

/// Spelled-out duration — "2 hr 15 min" / "45 min" (detail hero + About "Run Time").
pub(crate) fn dur_long(ms: i64) -> String {
    let mins = (ms / 60_000).max(0);
    let (h, m) = (mins / 60, mins % 60);
    if h > 0 {
        nj_platform::i18n::msg::core_duration_long_hours(h, m)
    } else {
        nj_platform::i18n::msg::core_duration_long_minutes(m)
    }
}

/// Time-remaining for a Continue-Watching item — "8 min left" / "1 hr 2 min left" (rounded up to
/// the next whole minute, floored at 1). `remaining_ms` is duration − viewOffset.
pub(crate) fn time_left(remaining_ms: i64) -> String {
    let mins = ((remaining_ms + 59_999) / 60_000).max(1);
    let (h, m) = (mins / 60, mins % 60);
    if h > 0 {
        nj_platform::i18n::msg::core_time_left_hours(h, m)
    } else {
        nj_platform::i18n::msg::core_time_left_minutes(m)
    }
}

/// How far the TV's local time runs ahead of UTC at `unix_s`, in seconds — the zone the set is
/// configured for (on webOS `/etc/localtime` links to the zone file the Settings app writes), with
/// its summer time. 0 when the C library cannot say.
pub(crate) fn local_offset_s(unix_s: i64) -> i64 {
    let t = unix_s as libc::time_t;
    // SAFETY: `localtime_r` writes only into the `tm` it is handed; both outlive the call.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() { return 0; }
    i64::from(tm.tm_gmtoff)
}

/// **The local time of day at an epoch second under a zone offset** — the adapter for a caller
/// that holds UTC seconds and a [`local_offset_s`] (the Live TV guide's column times) rather than a
/// reading taken from the wall clock.
///
/// It decides nothing: the reading is built here and the FORMAT is [`time_of_day`]'s, so the guide
/// and the player's ends-at line cannot disagree about whether the household reads `21:40` or
/// `9:40 PM`.
///
/// Its one caller is the Live TV guide (`screens/livetv.rs`, programme times), which reads the UTC
/// seconds off the clock once and keeps the offset beside them; the test below pins the reading it
/// builds.
pub(crate) fn time_of_day_at(unix_s: i64, offset_s: i64) -> String {
    let s = (unix_s + offset_s).rem_euclid(86_400);
    let hour = u8::try_from(s / 3600).unwrap_or(0);
    let minute = u8::try_from(s % 3600 / 60).unwrap_or(0);
    time_of_day(LocalTime { hour, minute })
}

/// Playback clock — "1:23:45" past the hour, else "3:45" (scrubber clocks, chapter stamps).
pub(crate) fn clock(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    let (h, m, sec) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

/// A wall-clock reading in the viewer's LOCAL time: `hour` 0..24, `minute` 0..60.
///
/// A value, not a clock: everything that decides what to draw from it takes one of these, so the
/// decision is testable without a wall clock anywhere in the test.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LocalTime {
    pub(crate) hour: u8,
    pub(crate) minute: u8,
}

thread_local! {
    /// The last resolved reading, with the epoch SECOND it was read at. The transport redraws on
    /// every clock tick and the detail hero on every scroll frame; one comparison per frame is the
    /// difference between a display capability and a per-frame `localtime_r` and its lock.
    static LOCAL_NOW: std::cell::Cell<Option<(libc::time_t, LocalTime)>> = const { std::cell::Cell::new(None) };
}

/// **The television's local wall clock, or `None` when the platform cannot answer.**
///
/// The only wall-clock read in `ui/`, and it is a DISPLAY capability. `check-deps.sh`'s `wall` rule
/// keeps `Instant::now`/`SystemTime::now` out of this layer so logical state ticks on the frame
/// clock instead (spec §4.1) — and this is the case that rule cannot cover, because the hour on the
/// viewer's own watch is not a function of frame time. It therefore reaches neither logical state,
/// nor the ruler, nor anything stored or replayed as state: a label is the whole of its output, and
/// it is read at draw time only.
///
/// It reads `CLOCK_REALTIME` and asks the C library for the local offset, which is the ONLY source
/// this app has: webOS's `localeInfo` carries a clock FORMAT (`i18n::Clock`) and no time zone, and
/// nothing in the tree has ever asked it for one. `docs/parity-gaps.md` records the consequence —
/// `localtime_r` may not follow a user's own timezone adjustment on webOS 4.5 — so a wrong answer
/// here is possible and is treated as one: the caller draws the line only when this returns a
/// reading, and no behaviour of the app depends on it.
///
/// Cached per epoch SECOND (`LOCAL_NOW`). Main thread only, like every other draw capability.
pub(crate) fn local_now() -> Option<LocalTime> {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `clock_gettime` writes exactly one `timespec` into memory we own, and takes its
    // clock id by value.
    if unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut ts) } != 0 {
        return None;
    }
    // `time_t` is the C library's own width on this target (32-bit on the television, 64-bit on a
    // host) and is carried as-is: converting it would be a no-op on one and a narrowing on the
    // other, and nothing here does arithmetic on it.
    let secs = ts.tv_sec;
    if let Some((at, cached)) = LOCAL_NOW.with(std::cell::Cell::get) {
        if at == secs {
            return Some(cached);
        }
    }
    // SAFETY: `localtime_r` is the reentrant door (`localtime` returns a shared static, which a
    // second reader on a worker thread would race); it writes into the `tm` we own and answers
    // NULL when the time cannot be converted.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&ts.tv_sec, &mut tm) }.is_null() {
        return None;
    }
    // A `tm` outside its own field range is not a reading, and must not become one.
    let now = LocalTime {
        hour: u8::try_from(tm.tm_hour).ok()?,
        minute: u8::try_from(tm.tm_min).ok()?,
    };
    LOCAL_NOW.with(|slot| slot.set(Some((secs, now))));
    Some(now)
}

/// Does this session print clock times on a 12-hour dial?
///
/// The authoritative answer is the television's own (`localeInfo.clock`, resolved into
/// `nj_platform::i18n::LocaleContext::clock`): `H12`/`H24` are explicit settings. `Locale`, the
/// default, means "the locale's own convention", and of the four shipped UI languages that is the
/// 12-hour form for English alone — es-ES, be-BY and ru-RU all write `21:40`. It is the LANGUAGE
/// and not the formatting LOCALE because the language is what the viewer chose in Settings; an
/// `en-GB` formatting locale strictly prefers 24-hour and is the one case this cannot see.
fn twelve_hour_clock() -> bool {
    use nj_platform::i18n::{Clock, Language};
    match nj_platform::i18n::current().clock() {
        Clock::H12 => true,
        Clock::H24 => false,
        Clock::Locale => nj_platform::i18n::current().language() == Language::En,
    }
}

/// A clock time as the viewer's settings spell it — `21:40`, or `9:40 PM` on a 12-hour dial.
///
/// Numerals and the separator are the plain ASCII ones, like every other playback clock in the app
/// ([`clock`]), and NOT the formatting locale's `DecimalFormatter` output: this string is drawn in
/// the transport's own clock row, and a viewer reading it in a second numeral system beside the
/// elapsed clock would be looking at two clocks from two different worlds. The HOUR CYCLE and the
/// day period are the only localized decisions, which is the right split — that is what the
/// television's clock setting actually changes.
pub(crate) fn time_of_day(at: LocalTime) -> String {
    if twelve_hour_clock() {
        let hour = match at.hour % 12 {
            0 => 12,
            hour => hour,
        };
        let period = if at.hour < 12 {
            nj_platform::i18n::msg::core_day_period_am()
        } else {
            nj_platform::i18n::msg::core_day_period_pm()
        };
        format!("{hour}:{:02} {period}", at.minute)
    } else {
        format!("{}:{:02}", at.hour, at.minute)
    }
}

/// When a playback with `remaining_ms` left lands on the viewer's clock — `None` when there is
/// nothing to promise: an unknown duration (a live stream), or one already at its end.
///
/// Rounded to the NEAREST minute, because this is a promise the viewer holds against their own
/// watch. [`time_left`] rounds UP because a countdown must not reach zero before the last second,
/// which is the opposite requirement — and flooring, the third option, would name the minute
/// before last for the whole of the final one. It wraps through midnight, the ordinary case for a
/// film started late, and deliberately does not name the date: a viewer watching a film cross
/// midnight does not need to be told which day they are in.
pub(crate) fn ends_at(now: LocalTime, remaining_ms: i64) -> Option<LocalTime> {
    if remaining_ms <= 0 {
        return None;
    }
    let now_minute = i64::from(now.hour) * 60 + i64::from(now.minute);
    let at = (now_minute + remaining_ms.saturating_add(30_000) / 60_000).rem_euclid(24 * 60);
    Some(LocalTime {
        hour: u8::try_from(at / 60).ok()?,
        minute: u8::try_from(at % 60).ok()?,
    })
}

/// The ends-at SENTENCE for one already-resolved local minute — `"Ends at 9:40 PM"`.
///
/// The prewarm's door: it resolves the minute once ([`ends_at`]) and then warms this string, so
/// the text it uploads is the very text the draw asks for rather than a second reading of the
/// clock that could land in the next minute.
pub(crate) fn ends_at_sentence(at: LocalTime) -> String {
    nj_platform::i18n::msg::core_ends_at(&time_of_day(at))
}

/// [`ends_at`] off the live wall clock — the line the player HUD and the detail hero both draw.
/// ONE home for it: the two surfaces promise the same time about the same item, and a second
/// spelling is exactly the drift this module exists to prevent.
pub(crate) fn ends_at_line(remaining_ms: i64) -> Option<String> {
    ends_at(local_now()?, remaining_ms).map(ends_at_sentence)
}

#[cfg(test)]
#[test]
fn the_ends_at_minute_is_a_promise_rounded_through_midnight() {
    let at = |hour, minute| LocalTime { hour, minute };
    // 40 min 20 s left at 21:12 lands at 21:52 — the NEAREST minute, not the next one.
    assert_eq!(ends_at(at(21, 12), 40 * 60_000 + 20_000), Some(at(21, 52)));
    // …and the 40 s above the half-minute rounds UP rather than naming the minute before last.
    assert_eq!(ends_at(at(21, 12), 40 * 60_000 + 40_000), Some(at(21, 53)));
    // A film started late crosses midnight; the date is not part of the promise.
    assert_eq!(ends_at(at(23, 30), 45 * 60_000), Some(at(0, 15)));
    assert_eq!(ends_at(at(23, 59), 60_000), Some(at(0, 0)));
    // Nothing to promise: an unknown duration, a live stream, an item already at its end.
    assert_eq!(ends_at(at(10, 0), 0), None);
    assert_eq!(ends_at(at(10, 0), -1), None);
}

#[cfg(test)]
#[test]
fn the_clock_time_follows_the_televisions_hour_cycle() {
    let at = |hour, minute| LocalTime { hour, minute };
    let _en = nj_platform::i18n::language_on_this_thread_for_test(nj_platform::i18n::Preference::En);
    // English takes the 12-hour form under `Clock::Locale`, with the day period after it.
    assert_eq!(time_of_day(at(21, 40)), "9:40 PM");
    assert_eq!(time_of_day(at(0, 5)), "12:05 AM");
    assert_eq!(time_of_day(at(12, 0)), "12:00 PM");
    assert_eq!(ends_at_sentence(at(21, 40)), "Ends at 9:40 PM");
}

#[cfg(test)]
#[test]
fn a_24_hour_ui_language_writes_the_clock_without_a_day_period() {
    let at = |hour, minute| LocalTime { hour, minute };
    for language in [
        nj_platform::i18n::Preference::Es,
        nj_platform::i18n::Preference::Be,
        nj_platform::i18n::Preference::Ru,
    ] {
        let _guard = nj_platform::i18n::language_on_this_thread_for_test(language);
        assert_eq!(time_of_day(at(21, 40)), "21:40", "{}", language.tag());
        // No zero padding: the locale's own `H:mm`, not `HH:mm`.
        assert_eq!(time_of_day(at(9, 40)), "9:40", "{}", language.tag());
        assert_eq!(time_of_day(at(0, 0)), "0:00", "{}", language.tag());
    }
}

/// An episode's ADDRESS inside its show — `"S2, E3"`, with no title. The detail page's hero meta
/// line draws it bare (the title band above it already IS the episode's name, so repeating it there
/// would be the one line on the page that says nothing new), and [`episode_kicker`] is this plus the
/// title. It lives here rather than as a `format!` beside its one caller because the two spellings
/// have to stay one vocabulary: a page that said "S2, E3" while the HUD said "S2E3" for the same
/// leaf is exactly the drift this module exists to prevent, and nothing but shared code enforces it.
/// **An episode's ADDRESS — `S1 · E3`** — the identifier printed inside a still's artwork.
///
/// `Library Screens.dc.html` E is why it is the printed line rather than the episode's name: "four
/// tiles of one show differ only by number, so the number cannot be the thing behind focus. The
/// episode's *name* can: it distinguishes nothing until you have already picked a tile."
///
/// **Both parts are optional and the separator comes from what is PRESENT**, because a server that
/// sent no season or episode index is an ordinary answer here rather than a broken one — a specials
/// folder, a date-numbered series, an item mid-scan. With neither it is empty and the caller draws
/// nothing, not a line of leftover dots.
///
/// The MIDDOT is what separates this from [`episode_ordinal`]'s `S1, E3`, and the two are kept
/// apart deliberately: this one is a printed mark on artwork, sized and inked as its own line,
/// while the ordinal is a run inside sentences elsewhere in the app.
pub(crate) fn episode_address(season: i64, index: i64) -> String {
    let mut parts: Vec<String> = Vec::new();
    if season > 0 {
        parts.push(nj_platform::i18n::msg::core_season(season));
    }
    if index > 0 {
        parts.push(nj_platform::i18n::msg::core_episode(index));
    }
    parts.join(" \u{b7} ")
}

/// A collection's size — `"1 item"`, `"12 items"`. ONE formatter for the collection page's meta
/// line and every collection tile's caption, so the two cannot count one collection two ways.
pub(crate) fn item_count(n: i64) -> String {
    nj_platform::i18n::msg::browse_search_items(n)
}

pub(crate) fn episode_ordinal(season: i64, index: i64) -> String {
    nj_platform::i18n::msg::core_episode_ordinal(index, season)
}

/// The source attribution — `"Shared by friend"` — or `None` when there is nobody to credit.
///
/// **This is the WORDS and not the RULE.** `handle` arrives already decided:
/// `plex::servers::owner_credit` is the one place that says whether a server is credited to
/// anybody, `plex::ServerFacts::handle` is where its answer rests, and every caller here reads
/// that field. So an empty handle does not mean "an owned server" — it means *our own server, or
/// the household's server whichever Plex Home profile is watching, or a share plex.tv has not
/// named* — and this function must never grow a second opinion about which of those it is. The
/// field it reads used to be plex.tv's raw `sourceTitle`, which is how the app came to tell a
/// managed user that their own house's library was "Shared by" the person who pays for it.
///
/// `None` rather than an empty `String`, because ABSENCE is what the design specifies: no
/// separator, no empty run, no draw call. Both call sites were hand-rolling that guard.
///
/// ONE formatter for the same reason [`episode_kicker`] is one: this phrase is drawn by the hero's
/// meta line, the detail page's facts row and (with a sentence after it) the Library's failure
/// read-out. It was written twice with two different empty-handle behaviours and interpolated a
/// third time inline — exactly the drift this module exists to prevent.
pub(crate) fn shared_by(handle: &str) -> Option<String> {
    (!handle.is_empty()).then(|| nj_platform::i18n::msg::core_shared_by(handle))
}

/// The episode kicker — `"S2, E3 · Laura"`, the [`episode_ordinal`] with the episode's title after
/// it. ONE formatter, because this string is drawn by the transport HUD (the now-playing item), the
/// route's pre-roll ctx line and the Up Next caption, and the whole point of the last two is that
/// they read identically to the first. It was three separate literals before, with nothing keeping
/// them in step.
pub(crate) fn episode_kicker(season: i64, index: i64, title: &str) -> String {
    format!("{} \u{b7} {title}", episode_ordinal(season, index))
}

/// The media badge for a video version — `"4K"` / `"1080p"` / `"SD"`, or None when the item has no
/// video (a show container, a music item, an unparsed response).
///
/// `res` is PMS's `Media.videoResolution` and is PREFERRED over the frame size, because the frame
/// size is the STORED one: a 2.35:1 1080p film is 1918x802 on the dev server, and a height rule
/// would badge it 720p. Verified values are `"4k"`, `"1080"`, `"720"`, `"576"`, `"sd"` — and PMS
/// sends every one of them as a numeric-looking STRING, which is exactly the shape this maps.
/// `width`/`height` are only the fallback for a version that omits the class.
pub(crate) fn resolution(res: &str, width: i64, height: i64) -> Option<String> {
    let r = res.trim().to_ascii_lowercase();
    if !r.is_empty() {
        // "4k"/"8k" are already the badge; a bare number is a scan-line count ("1080" → "1080p");
        // anything else (e.g. "sd") is a class name and reads as itself, upper-cased.
        return Some(match r.as_str() {
            _ if r.chars().all(|c| c.is_ascii_digit()) => format!("{r}p"),
            _ => r.to_ascii_uppercase(),
        });
    }
    // No class: fall back to the frame WIDTH, which (unlike height) is constant across aspect
    // ratios. Thresholds sit below each nominal width (3840/2560/1920/1280/1024) so a cropped or
    // anamorphic frame still lands in its own class, and the buckets are the SAME vocabulary the
    // class path emits — the two paths must not disagree about the same file.
    // saturating: these are wire values via the lenient `de_i64`, so a garbage 19-digit height
    // must not overflow (a debug-build panic, a silently wrapped badge in release)
    let w = if width > 0 {
        width
    } else {
        height.saturating_mul(16) / 9
    };
    Some(match w {
        w if w <= 0 => return None,
        w if w >= 3000 => "4K".to_string(),
        w if w >= 2400 => "1440p".to_string(),
        w if w >= 1700 => "1080p".to_string(),
        w if w >= 1100 => "720p".to_string(),
        w if w >= 900 => "576p".to_string(),
        _ => "SD".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::{resolution, time_of_day, time_of_day_at, LocalTime};

    /// A time of day is the local wall clock: the offset applies, and it wraps past midnight.
    #[test]
    fn a_time_of_day_reads_on_the_local_clock() {
        let utc_0730 = 1_765_092_600; // 2025-12-07T07:30:00Z
        let at = |hour, minute| time_of_day(LocalTime { hour, minute });
        // The zone offset is the caller's and the reading is built from it; the hour CYCLE and the
        // day period stay `time_of_day`'s decision, which is why these compare against it rather
        // than spelling "18:30" (`the_clock_time_follows_the_televisions_hour_cycle` owns that).
        assert_eq!(time_of_day_at(utc_0730, 0), at(7, 30));
        assert_eq!(time_of_day_at(utc_0730, 11 * 3600), at(18, 30));
        assert_eq!(time_of_day_at(utc_0730, -8 * 3600), at(23, 30));
        assert_eq!(time_of_day_at(utc_0730, 5 * 3600 + 45 * 60), at(13, 15));
        // Midnight wraps instead of naming hour 24.
        assert_eq!(time_of_day_at(utc_0730, 17 * 3600), at(0, 30));
    }

    /// The mapping is fed PMS's own values, and PMS string-encodes them — including the ones that
    /// look like integers ("1080"), which is the case that must come out as "1080p" and not as a
    /// number or an empty badge.
    #[test]
    fn resolution_labels_pms_string_encoded_classes() {
        // verified live on the dev server: every videoResolution is a JSON string
        assert_eq!(resolution("4k", 3840, 2160).as_deref(), Some("4K"));
        assert_eq!(resolution("1080", 1920, 1080).as_deref(), Some("1080p"));
        assert_eq!(resolution("720", 1280, 720).as_deref(), Some("720p"));
        assert_eq!(resolution("576", 1024, 576).as_deref(), Some("576p"));
        assert_eq!(resolution("sd", 826, 452).as_deref(), Some("SD"));
        // whitespace/casing from the wire must not produce a second spelling of a badge
        assert_eq!(resolution(" 4K ", 0, 0).as_deref(), Some("4K"));
        // the class WINS over the frame size: a 2.35:1 1080p film is 1918x802 (a height rule
        // would call it 720p, a width rule 1080p — either way the server's own answer decides)
        assert_eq!(resolution("1080", 1918, 802).as_deref(), Some("1080p"));
    }

    #[test]
    fn resolution_falls_back_to_frame_width() {
        assert_eq!(resolution("", 3840, 2160).as_deref(), Some("4K"));
        assert_eq!(resolution("", 1918, 802).as_deref(), Some("1080p")); // scope 1080p, by WIDTH
        assert_eq!(resolution("", 1280, 720).as_deref(), Some("720p"));
        assert_eq!(resolution("", 720, 480).as_deref(), Some("SD"));
        // the fallback speaks the class path's vocabulary: the same file must not badge "576p"
        // with a videoResolution and "SD" without one
        assert_eq!(
            resolution("", 1024, 576).as_deref(),
            resolution("576", 1024, 576).as_deref()
        );
        assert_eq!(resolution("", 0, 1080).as_deref(), Some("1080p")); // width absent → from height
        assert_eq!(resolution("", 0, 0), None); // no video at all (a show container) → no badge
    }
}

/// A calendar date from a Plex `YYYY-MM-DD` — `"1 Feb 1921"`. ONE spelling, because the same value
/// is now drawn by two screens: detail's episode air dates and the person page's Born/Died line.
/// `year` is the fallback when the item carries only a year (an episode with no `originallyAvailableAt`);
/// pass 0 when there is none, and an unparseable date yields the empty string rather than a
/// half-formatted one — every caller draws a date line only when it is non-empty.
pub(crate) fn pretty_date(iso: &str, year: i64) -> String {
    let parts: Vec<&str> = iso.split('-').collect();
    if parts.len() == 3 {
        if let (Ok(y), Ok(mo), Ok(da)) = (
            parts[0].parse::<i64>(),
            parts[1].parse::<usize>(),
            parts[2].parse::<i64>(),
        ) {
            if let (Ok(y), Ok(m), Ok(d)) = (i32::try_from(y), u8::try_from(mo), u8::try_from(da)) {
                if let Some(date) = nj_platform::i18n::current().date(y, m, d) { return date; }
            }
        }
    }
    if year > 0 {
        year.to_string()
    } else {
        String::new()
    }
}

/// The units a review score is quoted in — the one thing about a provider the formatters need.
/// The caller maps its own notion of a provider onto this (`screens::detail` maps
/// `metadata::RatingArt`), so the library names no provider and no application type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RatingScale {
    /// Out of ten, one decimal, with a trailing "/10" — IMDb ("7.4").
    OutOfTen,
    /// A whole percentage — Rotten Tomatoes and TMDB ("91%").
    Percent,
}

/// A review score, in the shape its own provider publishes it. PMS normalises every provider onto
/// one 0–10 scale, which is not how any of them are quoted: Rotten Tomatoes and TMDB are
/// PERCENTAGES (9.1 → "91%") and IMDb is out of ten ("7.4"). Printing the raw 9.1 beside a tomato
/// would read as a 9.1% score, so the badge's number is put back into the provider's own units here.
pub(crate) fn rating_score(scale: RatingScale, value: f64) -> String {
    match scale {
        RatingScale::OutOfTen => nj_platform::i18n::current().decimal((value * 10.0).round() as i64, 1),
        RatingScale::Percent => percent((value * 10.0).round().clamp(0.0, 100.0) as i64),
    }
}

/// A whole percentage in the UI locale: the catalog pattern owns the sign's placement (Spanish and
/// Belarusian set it off with a no-break space; English does not).
pub(crate) fn percent(value: i64) -> String {
    nj_platform::i18n::msg::core_percent(&nj_platform::i18n::current().number(value))
}

/// `value` rounded to `scale` fractional digits, in the UI locale's numerals and separators.
pub(crate) fn decimal(value: f64, scale: i16) -> String {
    let factor = 10i64.pow(u32::try_from(scale).unwrap_or(0)) as f64;
    nj_platform::i18n::current().decimal((value * factor).round() as i64, scale)
}

/// [`decimal`] that always carries a sign, as a delta is written (`+0.4`, `-1.2`).
pub(crate) fn signed_decimal(value: f64, scale: i16) -> String {
    let factor = 10i64.pow(u32::try_from(scale).unwrap_or(0)) as f64;
    let scaled = (value * factor).round() as i64;
    let digits = nj_platform::i18n::current().decimal(scaled, scale);
    if scaled >= 0 {
        format!("+{digits}")
    } else {
        digits
    }
}

/// A bitrate given in kbps: `28.9 Mbps` from a megabit up, otherwise whole `640 kbps`, in the UI
/// locale's numerals and unit spelling.
pub(crate) fn bitrate(kbps: i64) -> String {
    if kbps >= 1000 {
        nj_platform::i18n::msg::widgets_tracks_mbps(&decimal(kbps as f64 / 1000.0, 1))
    } else {
        nj_platform::i18n::msg::widgets_tracks_kbps(&nj_platform::i18n::current().number(kbps))
    }
}

/// A byte count in binary units with the UI locale's numerals — `2.50 GB`, `12.3 MB`, `640 kB`.
/// `scales` is the number of fractional digits for GB, MB and kB respectively; a count below a
/// kilobyte is whole bytes (`B`).
pub(crate) fn bytes(bytes: i64, scales: (i16, i16, i16)) -> String {
    use nj_platform::i18n::msg;
    const K: f64 = 1024.0;
    let b = bytes as f64;
    if b >= K * K * K {
        msg::core_unit_gb(&decimal(b / (K * K * K), scales.0))
    } else if b >= K * K {
        msg::core_unit_mb(&decimal(b / (K * K), scales.1))
    } else if b >= K {
        msg::core_unit_kb(&decimal(b / K, scales.2))
    } else {
        msg::core_unit_b(&nj_platform::i18n::current().number(bytes))
    }
}

/// The unit that trails a score, set a rung down in tertiary ink — see `widgets::RatingCell`.
///
/// Only an out-of-ten score (IMDb's) has one. A percentage carries its `%` inside [`rating_score`] because there the sign
/// is part of the number, whereas "/10" is a note about the SCALE: it is what stops an 8.1 being
/// read against the 69% beside it, and it is the reason the two can share a row at all.
pub(crate) fn rating_suffix(scale: RatingScale) -> &'static str {
    match scale {
        RatingScale::OutOfTen => "/10",
        RatingScale::Percent => "",
    }
}
