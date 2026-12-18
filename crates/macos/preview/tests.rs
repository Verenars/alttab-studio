use super::{Discovery, Resolution, Scheduler};
use std::{cell::Cell, collections::VecDeque};

type TestResult = Result<(), &'static str>;

fn request(s: &Scheduler<u32>, generation: u64, ids: &[u32]) -> Option<Discovery> {
    s.request(
        generation,
        ids.to_vec(),
        Resolution::for_display(1.),
        |_, _, _| {},
    )
}

#[test]
fn rapid_changes_keep_only_the_latest_page_in_caller_order() -> TestResult {
    let s = Scheduler::new();
    let a = request(&s, 1, &[1]).ok_or("missing A")?;
    assert!(request(&s, 1, &[2]).is_none());
    assert!(request(&s, 1, &[4, 3]).is_none());
    let c = s.complete(a.batch, a.ids.into()).ok_or("missing C")?;
    assert_eq!(c.ids, [4, 3]);
    assert!(!s.current(a.batch));
    assert!(s.current(c.batch));
    assert_eq!(s.take_next(|id| *id), None);
    assert!(s.complete(c.batch, c.ids.into()).is_none());
    assert_eq!(s.take_next(|id| *id), Some(4));
    assert_eq!(s.take_next(|id| *id), Some(3));
    Ok(())
}

#[test]
fn cancel_or_empty_page_discards_waiting_and_superseded_results() -> TestResult {
    for empty in [true, false] {
        let s = Scheduler::new();
        let a = request(&s, 1, &[1]).ok_or("missing A")?;
        assert!(request(&s, 1, &[2]).is_none());
        if empty {
            assert!(request(&s, 1, &[]).is_none());
        } else {
            s.cancel();
        }
        assert!(!s.current(a.batch));
        assert!(s.complete(a.batch, a.ids.into()).is_none());
        assert_eq!(s.take_next(|id| *id), None);
        assert!(request(&s, 1, &[3]).is_some());
    }
    Ok(())
}

#[test]
fn old_callback_cannot_release_a_new_generation_or_publish_its_jobs() -> TestResult {
    let s = Scheduler::new();
    let a = request(&s, 10, &[1]).ok_or("missing A")?;
    s.cancel();
    assert!(request(&s, 11, &[2]).is_none());
    let b = s.complete(a.batch, a.ids.into()).ok_or("missing B")?;
    assert_eq!(b.batch.generation, 11);
    assert!(s.complete(a.batch, [1].into()).is_none());
    assert!(request(&s, 12, &[3]).is_none());
    let c = s.complete(b.batch, b.ids.into()).ok_or("missing C")?;
    assert_eq!(c.batch.generation, 12);
    assert_eq!(s.take_next(|id| *id), None);
    Ok(())
}

#[test]
fn denied_permission_and_discovery_errors_release_the_slot() -> TestResult {
    let s = Scheduler::new();
    let a = request(&s, 1, &[1]).ok_or("missing A")?;
    assert!(!s.permitted(a.batch, || false));
    assert!(s.complete(a.batch, VecDeque::new()).is_none());
    let b = request(&s, 1, &[2]).ok_or("missing B")?;
    assert!(s.permitted(b.batch, || true));
    assert!(request(&s, 2, &[3]).is_none());
    let c = s.complete(b.batch, VecDeque::new()).ok_or("missing C")?;
    assert_eq!(c.ids, [3]);
    assert_eq!(s.take_next(|id| *id), None);
    Ok(())
}

#[test]
fn replacement_during_preflight_cannot_start_stale_discovery() -> TestResult {
    let s = Scheduler::new();
    let a = request(&s, 1, &[1]).ok_or("missing A")?;
    assert!(!s.permitted(a.batch, || {
        assert!(request(&s, 1, &[2]).is_none());
        true
    }));
    let checked = Cell::new(false);
    assert!(!s.permitted(a.batch, || {
        checked.set(true);
        true
    }));
    assert!(!checked.get());
    let b = s.complete(a.batch, VecDeque::new()).ok_or("missing B")?;
    assert_eq!(b.ids, [2]);
    Ok(())
}

#[test]
fn old_screenshots_hold_their_slots_but_queued_images_are_dropped() -> TestResult {
    let s = Scheduler::new();
    let a = request(&s, 1, &[1, 2, 3]).ok_or("missing A")?;
    assert!(s.complete(a.batch, a.ids.into()).is_none());
    assert_eq!(s.take_next(|id| *id), Some(1));
    assert_eq!(s.take_next(|id| *id), Some(2));
    assert_eq!(s.take_next(|id| *id), None);
    let b = request(&s, 1, &[4]).ok_or("missing B")?;
    assert!(s.complete(b.batch, b.ids.into()).is_none());
    assert!(!s.current(a.batch));
    assert_eq!(s.take_next(|id| *id), None);
    s.finished();
    assert_eq!(s.take_next(|id| *id), Some(4));
    s.finished();
    assert_eq!(s.take_next(|id| *id), None);
    Ok(())
}

#[test]
fn narrowed_search_keeps_discovery_and_skips_filtered_windows() -> TestResult {
    let s = Scheduler::new();
    let page = request(&s, 1, &[1, 2, 3]).ok_or("missing page")?;
    s.restrict(&[2, 3]);
    assert!(s.current(page.batch));
    assert!(s.complete(page.batch, page.ids.into()).is_none());
    assert_eq!(s.take_next(|id| *id), Some(2));
    s.restrict(&[2]);
    assert_eq!(s.take_next(|id| *id), None);
    s.finished();
    let wider = request(&s, 1, &[1, 3]).ok_or("missing expansion")?;
    assert!(s.complete(wider.batch, wider.ids.into()).is_none());
    assert_eq!(s.take_next(|id| *id), Some(1));
    assert_eq!(s.take_next(|id| *id), Some(3));
    Ok(())
}

#[test]
fn narrowed_search_trims_waiting_discovery_in_place() -> TestResult {
    let s = Scheduler::new();
    let old = request(&s, 1, &[1]).ok_or("missing old page")?;
    assert!(request(&s, 2, &[3, 4, 5]).is_none());
    s.restrict(&[4]);
    let latest = s
        .complete(old.batch, old.ids.into())
        .ok_or("missing latest page")?;
    assert_eq!(latest.ids, [4]);
    assert!(s.current(latest.batch));
    Ok(())
}
