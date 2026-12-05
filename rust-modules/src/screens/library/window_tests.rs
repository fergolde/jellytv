//! Original Library window assertions, now run against the production owned layout.
use super::layout::{library_window, MAX_LIBRARY_PILLS};

    #[test]
    fn a_row_that_fits_draws_every_library_and_no_overflow() {
        let (start, len) = library_window(&[300.0, 260.0, 240.0], 0, 1500.0, 8.0, MAX_LIBRARY_PILLS);
        assert_eq!((start, len), (0, 3));
    }

    #[test]
    fn an_overflowing_row_always_keeps_the_selected_library() {
        let w = [400.0, 400.0, 400.0, 400.0, 400.0];
        // Wide enough for two pills, so three of the five cannot be drawn.
        let (start, len) = library_window(&w, 4, 1000.0, 8.0, MAX_LIBRARY_PILLS);
        assert!(len < w.len(), "the fixture must actually overflow, or this grades nothing");
        assert!(
            (start..start + len).contains(&4),
            "the window {start}..{} does not hold the selected library",
            start + len
        );
    }

    #[test]
    fn an_overflowing_row_starts_at_the_front_when_the_selection_is_there() {
        let w = [400.0, 400.0, 400.0, 400.0, 400.0];
        let (start, len) = library_window(&w, 0, 1000.0, 8.0, MAX_LIBRARY_PILLS);
        assert_eq!(start, 0);
        assert!(len < w.len());
    }

    #[test]
    fn a_pill_wider_than_the_band_is_still_drawn() {
        let (start, len) = library_window(&[4000.0, 300.0], 0, 1000.0, 8.0, MAX_LIBRARY_PILLS);
        assert_eq!((start, len), (0, 1));
    }

    /// **An overflowing row spends NO slot on an overflow control** (spec
    /// `bibliotecas-carpetas-pills` C1): the whole cap is libraries, and the window still holds the
    /// selected one. The `+N` that used to take a slot and a reserved width opened the Sources menu,
    /// a second list of the same libraries the strip above the page already names.
    #[test]
    fn an_overflowing_row_spends_no_slot_on_an_overflow_control() {
        let w = [120.0; 9];
        let (start, len) = library_window(&w, 8, 1500.0, 8.0, MAX_LIBRARY_PILLS);
        assert!(
            len < w.len(),
            "all {} were returned, so the fixture does not overflow",
            w.len()
        );
        assert!(
            len <= MAX_LIBRARY_PILLS,
            "{len} pills exceed the array the row holds"
        );
        assert!(
            (start..start + len).contains(&8),
            "the window {start}..{} does not hold the selected library",
            start + len
        );
    }

    /// The cap is the whole row now, so a row at the cap still draws every one of its pills.
    #[test]
    fn a_row_at_the_cap_draws_its_last_pill() {
        let w = [120.0; MAX_LIBRARY_PILLS];
        assert_eq!(
            library_window(&w, MAX_LIBRARY_PILLS - 1, 1500.0, 8.0, MAX_LIBRARY_PILLS),
            (0, MAX_LIBRARY_PILLS)
        );
    }
