//! A Jellyfin `BaseItemDto` → the [`PmsMovie`] row every shelf, grid and strip draws.
//!
//! The Jellyfin twin of [`super::parse_item`], reading the item's own fields: `Name`,
//! `ProductionYear`, `OfficialRating`, `RunTimeTicks`, `Overview`, `PremiereDate`, `UserData`,
//! `SeriesId`/`SeriesName`, `IndexNumber`/`ParentIndexNumber`, `ChildCount`/`RecursiveItemCount`,
//! the image tags and `MediaSources[0]`. The row it builds is the one `parse_item` builds from the
//! same item, field for field (graded below), so nothing a screen draws or a cache keys on moves.
use super::{clean, PmsMovie, KIND_CHANNEL, KIND_COLLECTION};
use crate::catalog::ServerId;
use crate::jf::models::BaseItemDto;
use crate::jf::{convert, ids, images, ticks};
use std::os::raw::c_int;

/// The item types a shelf or grid lists — `listable`'s Jellyfin spelling.
pub(crate) fn listable(it: &BaseItemDto) -> bool {
    matches!(it.kind.as_str(), "Movie" | "Series" | "Season" | "Episode" | "TvChannel")
}

/// `UserData.LastPlayedDate` as unix seconds, 0 for never — Continue Watching's merge order.
pub(crate) fn last_played(it: &BaseItemDto) -> i64 {
    it.user_data.as_ref().and_then(|u| u.last_played_date.as_deref()).map(convert::iso_to_unix).unwrap_or(0)
}

/// The row kind of a **folder** — a directory inside a library, listed by a non-recursive page
/// (`jf::api::lists_as_directory`). It is this data layer's to name and not a Plex type, so it
/// takes the next free slot after [`KIND_COLLECTION`](crate::catalog_fetch::KIND_COLLECTION) and
/// [`KIND_CHANNEL`](crate::catalog_fetch::KIND_CHANNEL). A folder is a CONTAINER: it is opened,
/// never played, so it carries no resume point and no watch state of its own.
pub(crate) const KIND_FOLDER: c_int = 6;

fn row_kind(jf_type: &str) -> c_int {
    match jf_type {
        "Series" => 1,
        "Season" => 2,
        "Episode" => 3,
        "BoxSet" => KIND_COLLECTION,
        "Folder" => KIND_FOLDER,
        "TvChannel" => KIND_CHANNEL,
        _ => 0,
    }
}

/// One item → one row. `sid` is the server the answer came from (captured by the spawning thread,
/// as for `parse_item`); `sec` the library it was listed under, 0 when the listing named none.
pub(crate) fn row(it: &BaseItemDto, sid: ServerId, sec: i64) -> PmsMovie {
    images::note_logo(it);
    let kind = row_kind(&it.kind);
    let ud = it.user_data.clone().unwrap_or_default();
    let mut m = PmsMovie { sid, sec, kind, ..Default::default() };
    m.aired = clean(it.premiere_date.as_deref().and_then(|d| d.get(..10)).unwrap_or(""));
    let series_key = ids::rating_key(it.series_id.as_deref().unwrap_or(""));
    let series_name = it.series_name.as_deref().unwrap_or("");
    match kind {
        3 => {
            m.show_rk = clean(&series_key);
            m.season_index = it.parent_index_number.unwrap_or(0) as c_int;
            m.show_title = clean(series_name);
            m.ep_index = it.index_number.unwrap_or(0) as c_int;
        }
        2 => {
            m.show_rk = clean(&series_key);
            m.season_index = it.index_number.unwrap_or(0) as c_int;
            m.show_title = clean(series_name);
        }
        _ => {}
    }
    // A collection has no watch or resume state of its own (see `parse_item`). A show or season
    // counts its episodes: `RecursiveItemCount` of them, `UnplayedItemCount` still to watch.
    let leaves = it.recursive_item_count.or(it.child_count).unwrap_or(0);
    let viewed_leaves = match ud.unplayed_item_count {
        Some(unplayed) => (leaves - unplayed).max(0),
        None if ud.played => leaves,
        None => 0,
    };
    m.unwatched = match kind {
        1 | 2 => viewed_leaves == 0 && leaves > 0,
        KIND_COLLECTION | KIND_CHANNEL | KIND_FOLDER => false,
        _ => !ud.played,
    };
    m.watched = match kind {
        1 | 2 => leaves > 0 && viewed_leaves >= leaves,
        KIND_COLLECTION | KIND_CHANNEL | KIND_FOLDER => false,
        _ => ud.played,
    };
    if kind == KIND_COLLECTION || kind == KIND_FOLDER {
        m.child_count = it.child_count.unwrap_or(0).max(0);
    }
    // …and only a FOLDER says how much of what it holds is unwatched. It is the same server field
    // a season's leaves are counted with above (`UserData.UnplayedItemCount`), read here for the
    // one kind whose tile has no artwork to carry that answer instead.
    if kind == KIND_FOLDER {
        m.unplayed_count = ud.unplayed_item_count.unwrap_or(0).max(0);
    }
    m.title = clean(&it.name);
    m.year = it.production_year.unwrap_or(0) as c_int;
    m.rating = clean(it.official_rating.as_deref().unwrap_or(""));
    m.dur_ns = ticks::to_ms(it.run_time_ticks.unwrap_or(0)) * 1_000_000;
    m.resume_ms = if matches!(kind, KIND_COLLECTION | KIND_FOLDER) { 0 } else { ticks::to_ms(ud.playback_position_ticks) };
    // Poster: an episode wears its series' poster (its own image is a 16:9 still, kept in `still`
    // for landscape tiles); a season without one of its own borrows the series'.
    let own = images::primary(it);
    let series_poster = images::series_primary(it);
    m.thumb = match kind {
        3 if !series_poster.is_empty() => series_poster,
        2 if own.is_empty() => series_poster,
        _ => own.clone(),
    };
    m.still = if kind == 3 { own } else { String::new() };
    m.art = images::backdrop(it);
    m.summary = clean(it.overview.as_deref().unwrap_or(""));
    m.rk = ids::rating_key(&it.id);
    if let Some(source) = it.media_sources.first() {
        (m.vcodec, m.acodec) = convert::primary_codecs(source);
        m.part = convert::part_key(&it.id, source);
    }
    if kind == KIND_CHANNEL {
        // A channel plays its live stream, and its caption is what is on now.
        m.part = convert::live_part(&it.id);
        m.summary = clean(it.current_program.as_ref().map_or("", |p| p.name.as_str()));
        m.resume_ms = 0;
    }
    if let Some(blur) = images::ultra_blur(it).and_then(|u| u.corners()) {
        m.blur = blur;
        m.has_blur = true;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dto(json: &str) -> BaseItemDto {
        serde_json::from_str(json).expect("fixture parses")
    }

    /// The row built from Jellyfin directly is the row the old two-step path built from the same
    /// item — every field, compared through the row's own serialization.
    fn same_as_converted(it: &BaseItemDto, sec: i64) {
        let sid = ServerId::from_raw(2);
        let direct = serde_json::to_value(row(it, sid, sec)).unwrap();
        let via_plex = serde_json::to_value(super::super::parse_item(&convert::item(it, sec), sid)).unwrap();
        assert_eq!(direct, via_plex, "{} ({})", it.name, it.kind);
    }

    #[test]
    fn every_kind_of_row_matches_the_converted_one() {
        let fixtures = [
            r#"{"Id":"36edf81507b5c8eda566778b2a316c29","Name":"Synthetic\nFilm","Type":"Movie",
                "ProductionYear":2014,"OfficialRating":"PG-13","Overview":"line one\r\nline two",
                "RunTimeTicks":81772160000,"PremiereDate":"2014-04-10T00:00:00.0000000Z",
                "ImageTags":{"Primary":"aaaa","Logo":"llll"},"BackdropImageTags":["bbbb"],
                "ImageBlurHashes":{"Backdrop":{"bbbb":"LEHV6nWB2yk8pyo0adR*.7kCMdnj"}},
                "UserData":{"PlaybackPositionTicks":435781990,"PlayCount":0,"Played":false},
                "MediaSources":[{"Id":"36edf81507b5c8eda566778b2a316c29","Container":"mkv,webm",
                  "DefaultAudioStreamIndex":2,"MediaStreams":[
                    {"Type":"Video","Index":0,"Codec":"hevc"},
                    {"Type":"Audio","Index":1,"Codec":"aac"},
                    {"Type":"Audio","Index":2,"Codec":"dts"}]}]}"#,
            r#"{"Id":"46edf81507b5c8eda566778b2a316c29","Name":"Watched","Type":"Movie",
                "ImageTags":{"Primary":"p"},"UserData":{"PlayCount":3,"Played":true}}"#,
            r#"{"Id":"aaaaaaaaaaaaa000000000000000000b","Type":"Episode","Name":"E",
                "SeriesId":"bbbbbbbbbbbbb000000000000000000c","SeriesName":"S","SeasonId":"ccccccccccccc000000000000000000d",
                "SeasonName":"Season 1","IndexNumber":3,"ParentIndexNumber":1,"SeriesPrimaryImageTag":"sp",
                "ParentBackdropItemId":"bbbbbbbbbbbbb000000000000000000c","ParentBackdropImageTags":["sb"],
                "ParentLogoItemId":"bbbbbbbbbbbbb000000000000000000c","ImageTags":{"Primary":"still"},
                "UserData":{"PlaybackPositionTicks":600000000,"Played":false}}"#,
            r#"{"Id":"aaaaaaaaaaaaa000000000000000001b","Type":"Episode","Name":"No show poster",
                "SeriesId":"bbbbbbbbbbbbb000000000000000000c","SeriesName":"S","IndexNumber":4,
                "ParentIndexNumber":1,"ImageTags":{"Primary":"still"}}"#,
            r#"{"Id":"ccccccccccccc000000000000000000d","Type":"Season","Name":"Season 1","IndexNumber":1,
                "SeriesId":"bbbbbbbbbbbbb000000000000000000c","SeriesName":"S","SeriesPrimaryImageTag":"sp",
                "ChildCount":8,"UserData":{"UnplayedItemCount":8,"Played":false}}"#,
            r#"{"Id":"ccccccccccccc000000000000000001d","Type":"Season","Name":"Season 2","IndexNumber":2,
                "SeriesId":"bbbbbbbbbbbbb000000000000000000c","SeriesName":"S","ImageTags":{"Primary":"own"},
                "RecursiveItemCount":6,"UserData":{"UnplayedItemCount":0,"Played":true}}"#,
            r#"{"Id":"ddddddddddddd000000000000000000e","Type":"Series","Name":"Midway","ChildCount":2,
                "RecursiveItemCount":20,"ImageTags":{"Primary":"sp"},"UserData":{"UnplayedItemCount":5,"Played":false}}"#,
            r#"{"Id":"ddddddddddddd000000000000000001e","Type":"Series","Name":"No counts","ImageTags":{"Primary":"sp"},
                "UserData":{"Played":true}}"#,
            r#"{"Id":"eeeeeeeeeeeee000000000000000000f","Type":"BoxSet","Name":"Trilogy","ChildCount":3,
                "RunTimeTicks":12000000000,"ImageTags":{"Primary":"bx"},
                "UserData":{"PlaybackPositionTicks":600000000,"PlayCount":2,"Played":true}}"#,
            r#"{"Id":"eeeeeeeeeeeee000000000000000001f","Type":"BoxSet","Name":"Odd","ChildCount":-1}"#,
            r#"{"Id":"fffffffffffff000000000000000000a","Type":"Trailer","Name":"Clip"}"#,
        ];
        for json in fixtures {
            for sec in [0, 77] {
                same_as_converted(&dto(json), sec);
            }
        }
    }

    #[test]
    fn an_episode_wears_its_series_poster_and_keeps_its_own_still() {
        let ep = dto(r#"{"Id":"aaaaaaaaaaaaa000000000000000000b","Type":"Episode","Name":"E",
            "SeriesId":"bbbbbbbbbbbbb000000000000000000c","SeriesName":"S","IndexNumber":3,"ParentIndexNumber":1,
            "SeriesPrimaryImageTag":"sp","ImageTags":{"Primary":"still"}}"#);
        let m = row(&ep, ServerId::UNSET, 0);
        assert_eq!((m.kind, m.season_index, m.ep_index, m.show_title.as_str()), (3, 1, 3, "S"));
        assert!(m.thumb.ends_with("/thumb/bbbbbbbbbbbbb000000000000000000c-sp"), "{}", m.thumb);
        assert!(m.still.ends_with("/thumb/aaaaaaaaaaaaa000000000000000000b-still"), "{}", m.still);
        assert_eq!(m.show_rk, ids::intern("bbbbbbbbbbbbb000000000000000000c").to_string());
    }

    /// **A folder is a container row**, not a film: it is opened, never played, so it has no resume
    /// point and no watch state of its own — and it keeps the child count the server sent, which is
    /// the one fact that says how much is inside it.
    ///
    /// This is the one place the row builder deliberately DIVERGES from the Plex facade
    /// (`convert::item` + `parse_item`), which has no folder type at all and would fold a directory
    /// into kind 0: nothing in the Plex vocabulary is a folder, so there is nothing to agree with.
    #[test]
    fn a_folder_row_is_a_container_with_no_watch_state() {
        let folder = dto(r#"{"Id":"36edf81507b5c8eda566778b2a316c29","Type":"Folder",
            "Name":"Season 1 extras","ChildCount":7,
            "UserData":{"PlaybackPositionTicks":600000000,"Played":true}}"#);
        let m = row(&folder, ServerId::UNSET, 12);
        assert_eq!((m.kind, m.sec), (KIND_FOLDER, 12));
        assert_eq!((m.title.as_str(), m.child_count), ("Season 1 extras", 7));
        assert!(!m.watched && !m.unwatched, "a folder has no watch state of its own");
        assert_eq!(m.resume_ms, 0, "and nothing to resume");
        assert!(m.thumb.is_empty() && m.still.is_empty(),
            "a folder carries no art, so its cell names itself (the grid's artless rule)");
    }

    /// **A folder says how many of its files are still unwatched** — its share of the one indicator
    /// the grid can show about a directory it has not opened (spec `bibliotecas-carpetas-pills`
    /// C2). It is `UserData.UnplayedItemCount`, the field shows and seasons have counted their
    /// leaves with since the port; a container is where a count of leaves MEANS something, so a
    /// film never carries one and neither does a collection, which has no watch state at all.
    #[test]
    fn a_folder_counts_the_files_inside_it_still_unwatched() {
        let folder = dto(r#"{"Id":"36edf81507b5c8eda566778b2a316c29","Type":"Folder",
            "Name":"Season 1 extras","ChildCount":9,
            "UserData":{"UnplayedItemCount":3,"Played":false}}"#);
        let m = row(&folder, ServerId::UNSET, 12);
        assert_eq!(m.kind, KIND_FOLDER);
        assert_eq!((m.child_count, m.unplayed_count), (9, 3));
        // No count (or no `UserData` at all) is ABSENT, not zero-of-everything-watched: the
        // indicator only ever appears on a count the server actually sent.
        for json in [
            r#"{"Id":"36edf81507b5c8eda566778b2a316c29","Type":"Folder","Name":"Extras","ChildCount":4}"#,
            r#"{"Id":"36edf81507b5c8eda566778b2a316c29","Type":"Folder","Name":"Extras","ChildCount":4,
                "UserData":{"Played":true}}"#,
        ] {
            assert_eq!(row(&dto(json), ServerId::UNSET, 0).unplayed_count, 0, "{json}");
        }
        // PRESERVE: a leaf carries no such count, whatever the server sent with it — a film has
        // no leaves inside it, so the field a folder's caption draws stays 0.
        for json in [
            r#"{"Id":"36edf81507b5c8eda566778b2a316c29","Type":"Movie","Name":"F",
                "UserData":{"UnplayedItemCount":2,"Played":false}}"#,
            r#"{"Id":"eeeeeeeeeeeee000000000000000000f","Type":"BoxSet","Name":"Trilogy",
                "ChildCount":3,"UserData":{"UnplayedItemCount":2}}"#,
        ] {
            assert_eq!(row(&dto(json), ServerId::UNSET, 0).unplayed_count, 0, "{json}");
        }
    }

    /// PRESERVE: a plain `Video`/`MusicVideo` — what a Home Videos or Music Videos library holds —
    /// is a row that plays like a film, exactly as `convert::item_kind` reads it. Only the folder
    /// is new.
    #[test]
    fn a_plain_video_still_reads_as_a_playable_row() {
        for t in ["Video", "MusicVideo", "Movie"] {
            let it = dto(&format!(r#"{{"Id":"36edf81507b5c8eda566778b2a316c29","Type":"{t}",
                "Name":"Holiday","RunTimeTicks":600000000,"UserData":{{"Played":false}}}}"#));
            let m = row(&it, ServerId::UNSET, 0);
            assert_eq!(m.kind, 0, "{t} opens like a film");
            assert_eq!(m.title, "Holiday");
            assert_eq!(m.dur_ns, 60_000 * 1_000_000, "{t}");
            assert!(m.unwatched, "{t}");
        }
    }

    #[test]
    fn only_the_four_listable_types_list() {
        for (t, ok) in [("Movie", true), ("Series", true), ("Season", true), ("Episode", true),
            ("BoxSet", false), ("Person", false), ("Trailer", false)]
        {
            assert_eq!(listable(&BaseItemDto { kind: t.into(), ..Default::default() }), ok, "{t}");
        }
    }

    /// **A Live TV channel is a row that plays.** It lists (the channel listing and Home's On Now
    /// shelf), is the channel kind, plays from the live part (which names no media source: a
    /// channel's source id is not its item id), captions with what is on now, and has no watched,
    /// unwatched or resume state of its own.
    #[test]
    fn a_live_tv_channel_is_a_row_that_plays() {
        let it = dto(r#"{"Id":"0123456789abcdef0123456789abcdef","Name":"NJ Test One","Type":"TvChannel",
            "Number":"1","ImageTags":{"Primary":"logo"},
            "CurrentProgram":{"Id":"fedcba9876543210fedcba9876543210","Name":"Test Card Hour","Type":"Program",
              "StartDate":"2026-12-02T01:00:00.0000000Z","EndDate":"2026-12-02T02:00:00.0000000Z"},
            "UserData":{"Played":false}}"#);
        assert!(listable(&it));
        let m = row(&it, ServerId::from_raw(2), 0);
        assert_eq!(m.kind, KIND_CHANNEL);
        assert_eq!(m.part, convert::live_part(&it.id));
        assert!(convert::is_live_part(&m.part) && convert::media_source_id(&m.part).is_none(), "{}", m.part);
        assert_eq!(m.title, "NJ Test One");
        assert_eq!(m.summary, "Test Card Hour");
        assert!(!m.thumb.is_empty(), "the channel's logo is its card");
        assert!(!m.watched && !m.unwatched && m.resume_ms == 0 && m.dur_ns == 0);
    }

    /// Many tuners (an IPTV playlist with no `tvg-logo`) give a channel no image. A film without a
    /// poster stays off Home, but a channel still reaches its shelf: its name is the card.
    #[test]
    fn a_channel_without_a_logo_still_reaches_home() {
        let channel = dto(r#"{"Id":"0123456789abcdef0123456789abcdef","Name":"No Logo","Type":"TvChannel"}"#);
        let film = dto(r#"{"Id":"1123456789abcdef0123456789abcdef","Name":"No Poster","Type":"Movie"}"#);
        let shelf = crate::jf::JfShelf {
            identifier: "home.livetv.onnow".into(),
            title: "On Now".into(),
            key: String::new(),
            section: 0,
            library: String::new(),
            items: vec![channel, film],
        };
        let built = super::super::project_jf(&[shelf], &[], ServerId::from_raw(2));
        let titles: Vec<&str> = built.shelves[0].items.iter().map(|m| m.title.as_str()).collect();
        assert_eq!(titles, ["No Logo"]);
    }
}