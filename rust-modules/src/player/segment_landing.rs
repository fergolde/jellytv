//! Has a `Segment` seek (webOS 4.x) actually reached the picture? A pure machine; the pump runs it.
//!
//! A Segment seek flushes, installs a new segment (`setTimeToDecode` + `sendSegmentEvent`), feeds
//! the landed keyframe and Plays once the prime is buffered. On some webOS 4 sets the pipeline
//! accepts all of that while the video sink stays on the old timeline: Play is accepted, the
//! demuxer has re-anchored, and nothing reaches the panel, so no watchdog of ours fired (the
//! stuck-seek watchdog only covers the reopen, before the keyframe anchors). Upstream PlxNative
//! #1313 and #1436/#1437 (reported, diagnosed and TV-verified on an LG C8, webOS 4.4.3).
//!
//! The rule: from the prime's Play, the seek is unresolved until the position callback has moved,
//! the position it reports lies on the video fed since the landing (fed time, between the landing
//! keyframe and the newest video fed), and, when this session's sink has ever sent its
//! displayed-frame counter, that counter has reported a positive count since the Play. A set that
//! never sends the counter (the C8 sends no callback numbered 46-49) lands on the clock alone; a
//! counter that first speaks after the Play still has to report a frame. If none of that happens
//! within [`PRESENTATION_MS`] of feeding being allowed, the pump reloads once at the target.
//! Time spent with feeding closed (viewer pause), a claim in flight or the Dolby Vision guard
//! holding the landing does not count.

/// How long a Segment seek may play without reaching the panel before it reloads at its target.
pub(crate) const PRESENTATION_MS: u32 = 4_000;

/// What the pump reads each frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Facts {
    /// Position callbacks since the session began (`SHARED.dg_vpres_ct`).
    pub position_ticks: u32,
    /// Positive displayed-frame counts since the session began (`SHARED.sink_displayed_seq`).
    pub displayed: u32,
    /// This session's sink has sent its displayed-frame counter at least once (a zero count too).
    pub counter_seen: bool,
    /// The newest reported position, in fed time (`SHARED.pres_fed`).
    pub position: i64,
    /// The video fed since the landing, in fed time: the landed keyframe to the newest video AU.
    pub runway: (i64, i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Baseline {
    position_ticks: u32,
    displayed: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Landing {
    /// Set when the prime's Play was accepted; `None` while the seek is still re-anchoring.
    play: Option<Baseline>,
    waiting_since: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// The picture follows the seek; the pump drops the landing.
    Landed,
    /// Not yet, and not overdue.
    Wait,
    /// Played for [`PRESENTATION_MS`] without reaching the panel: reload at the target.
    Reload,
}

impl Landing {
    /// The prime's Play was accepted. `before` is read BEFORE the Play call, so a callback that
    /// Play delivers synchronously counts, and one queued during the flush does not.
    pub(crate) fn played(&mut self, before: &Facts) {
        if self.play.is_none() {
            self.play = Some(Baseline { position_ticks: before.position_ticks, displayed: before.displayed });
        }
    }

    pub(crate) fn has_played(&self) -> bool {
        self.play.is_some()
    }

    /// One pump frame. `may_wait` is false while time must not count against the seek (feeding
    /// closed, a claim in flight, the Dolby Vision guard holding the landing).
    pub(crate) fn step(&mut self, facts: &Facts, now: u32, may_wait: bool) -> Step {
        let Some(base) = self.play else {
            return Step::Wait;
        };
        let clock_advanced = facts.position_ticks != base.position_ticks;
        let on_runway = facts.runway.0 <= facts.position && facts.position <= facts.runway.1;
        let displayed = !facts.counter_seen || facts.displayed != base.displayed;
        if clock_advanced && on_runway && displayed {
            return Step::Landed;
        }
        if !may_wait {
            self.waiting_since = None;
            return Step::Wait;
        }
        let since = *self.waiting_since.get_or_insert(now);
        if now.wrapping_sub(since) >= PRESENTATION_MS {
            Step::Reload
        } else {
            Step::Wait
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(ticks: u32, displayed: u32, counter_seen: bool, position: i64) -> Facts {
        Facts { position_ticks: ticks, displayed, counter_seen, position, runway: (10_000, 12_000) }
    }

    fn played(f: &Facts) -> Landing {
        let mut l = Landing::default();
        l.played(f);
        l
    }

    #[test]
    fn nothing_is_judged_before_the_prime_plays() {
        let mut l = Landing::default();
        assert_eq!(l.step(&facts(0, 0, false, 0), 0, true), Step::Wait);
        assert_eq!(l.step(&facts(0, 0, false, 0), PRESENTATION_MS * 3, true), Step::Wait);
    }

    #[test]
    fn a_seek_whose_sink_stays_on_the_old_timeline_reloads_after_the_deadline() {
        // Position callbacks keep coming, but from the OLD timeline: off the fed runway.
        let mut l = played(&facts(5, 3, true, 0));
        assert_eq!(l.step(&facts(9, 3, true, 50_000), 100, true), Step::Wait);
        assert_eq!(l.step(&facts(14, 3, true, 51_000), 100 + PRESENTATION_MS - 1, true), Step::Wait);
        assert_eq!(l.step(&facts(19, 3, true, 52_000), 100 + PRESENTATION_MS, true), Step::Reload);
    }

    #[test]
    fn a_session_that_sends_the_counter_needs_a_fresh_count() {
        let mut l = played(&facts(5, 3, true, 0));
        assert_eq!(l.step(&facts(6, 3, true, 10_500), 0, true), Step::Wait, "clock alone is not enough");
        assert_eq!(l.step(&facts(7, 4, true, 10_700), 10, true), Step::Landed);
    }

    #[test]
    fn a_session_with_no_counter_lands_on_the_clock_and_runway_alone() {
        // Upstream #1436: an LG C8 (webOS 4.4.3) sends no callback 46-49, and every in-place seek
        // played ~4 s and then reloaded.
        let mut l = played(&facts(5, 0, false, 0));
        assert_eq!(l.step(&facts(6, 0, false, 10_500), 0, true), Step::Landed);
    }

    #[test]
    fn a_counter_that_first_speaks_after_play_keeps_the_seek_pending_until_a_positive_count() {
        let mut l = played(&facts(5, 0, false, 0));
        // The counter spoke (a zero count): the session now has one, so it must count a frame.
        assert_eq!(l.step(&facts(6, 0, true, 10_500), 0, true), Step::Wait);
        assert_eq!(l.step(&facts(7, 1, true, 10_700), 10, true), Step::Landed);
    }

    #[test]
    fn a_frozen_clock_never_lands_even_on_the_runway() {
        let mut l = played(&facts(5, 3, false, 10_500));
        assert_eq!(l.step(&facts(5, 3, false, 10_500), 0, true), Step::Wait);
        assert_eq!(l.step(&facts(5, 3, false, 10_500), PRESENTATION_MS, true), Step::Reload);
    }

    #[test]
    fn time_with_feeding_closed_does_not_count() {
        let mut l = played(&facts(5, 3, true, 0));
        assert_eq!(l.step(&facts(5, 3, true, 0), 0, true), Step::Wait);
        assert_eq!(l.step(&facts(5, 3, true, 0), 3_000, false), Step::Wait, "paused");
        assert_eq!(l.step(&facts(5, 3, true, 0), 9_000, true), Step::Wait, "the budget restarts");
        assert_eq!(l.step(&facts(5, 3, true, 0), 9_000 + PRESENTATION_MS, true), Step::Reload);
    }

    #[test]
    fn played_keeps_the_first_baseline() {
        let mut l = played(&facts(5, 3, true, 0));
        l.played(&facts(9, 7, true, 0));
        assert_eq!(l.step(&facts(9, 7, true, 10_500), 0, true), Step::Landed);
    }
}
