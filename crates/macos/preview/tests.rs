use super::{Batch, Discovery, LEASE, Resolution, Scheduler, Scope};
use std::{cell::Cell, collections::VecDeque, time::Instant};

type TestResult = Result<(), &'static str>;

fn request(s: &Scheduler<u32>, generation: u64, ids: &[u32]) -> Option<Discovery> {
    request_at(s, generation, ids, Instant::now())
}

fn request_at(s: &Scheduler<u32>, generation: u64, ids: &[u32], now: Instant) -> Option<Discovery> {
    s.request(
        generation,
        ids.to_vec(),
        Resolution::for_display(1.),
        Scope::OnScreen,
        |_, _, _| {},
        now,
    )
}

fn complete(s: &Scheduler<u32>, batch: Batch, jobs: VecDeque<u32>) -> Option<Discovery> {
    s.complete(batch, jobs, Instant::now())
}

fn take(s: &Scheduler<u32>) -> Option<u32> {
    take_slot(s, Instant::now()).map(|(id, _)| id)
}

fn take_slot(s: &Scheduler<u32>, now: Instant) -> Option<(u32, u64)> {
    s.take_next(|id| *id, now)
}

#[test]
fn rapid_changes_keep_only_the_latest_page_in_caller_order() -> TestResult {
    let s = Scheduler::new();
    let a = request(&s, 1, &[1]).ok_or("missing A")?;
    assert!(request(&s, 1, &[2]).is_none());
    assert!(request(&s, 1, &[4, 3]).is_none());
    let c = complete(&s, a.batch, a.ids.into()).ok_or("missing C")?;
    assert_eq!(c.ids, [4, 3]);
    assert!(!s.current(a.batch));
    assert!(s.current(c.batch));
    assert_eq!(take(&s), None);
    assert!(complete(&s, c.batch, c.ids.into()).is_none());
    assert_eq!(take(&s), Some(4));
    assert_eq!(take(&s), Some(3));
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
        assert!(complete(&s, a.batch, a.ids.into()).is_none());
        assert_eq!(take(&s), None);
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
    let b = complete(&s, a.batch, a.ids.into()).ok_or("missing B")?;
    assert_eq!(b.batch.generation, 11);
    assert!(complete(&s, a.batch, [1].into()).is_none());
    assert!(request(&s, 12, &[3]).is_none());
    let c = complete(&s, b.batch, b.ids.into()).ok_or("missing C")?;
    assert_eq!(c.batch.generation, 12);
    assert_eq!(take(&s), None);
    Ok(())
}

#[test]
fn denied_permission_and_discovery_errors_release_the_slot() -> TestResult {
    let s = Scheduler::new();
    let a = request(&s, 1, &[1]).ok_or("missing A")?;
    assert!(!s.permitted(a.batch, || false));
    assert!(complete(&s, a.batch, VecDeque::new()).is_none());
    let b = request(&s, 1, &[2]).ok_or("missing B")?;
    assert!(s.permitted(b.batch, || true));
    assert!(request(&s, 2, &[3]).is_none());
    let c = complete(&s, b.batch, VecDeque::new()).ok_or("missing C")?;
    assert_eq!(c.ids, [3]);
    assert_eq!(take(&s), None);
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
    let b = complete(&s, a.batch, VecDeque::new()).ok_or("missing B")?;
    assert_eq!(b.ids, [2]);
    Ok(())
}

#[test]
fn old_screenshots_hold_their_slots_but_queued_images_are_dropped() -> TestResult {
    let s = Scheduler::new();
    let a = request(&s, 1, &[1, 2, 3]).ok_or("missing A")?;
    assert!(complete(&s, a.batch, a.ids.into()).is_none());
    let (first, slot) = take_slot(&s, Instant::now()).ok_or("missing image")?;
    assert_eq!((first, take(&s)), (1, Some(2)));
    assert_eq!(take(&s), None);
    let b = request(&s, 1, &[4]).ok_or("missing B")?;
    assert!(complete(&s, b.batch, b.ids.into()).is_none());
    assert!(!s.current(a.batch));
    assert_eq!(take(&s), None);
    s.finished(slot);
    assert_eq!(take(&s), Some(4));
    // A slot is freed once, not again for its successor.
    s.finished(slot);
    assert_eq!(take(&s), None);
    Ok(())
}

#[test]
fn narrowed_search_keeps_discovery_and_skips_filtered_windows() -> TestResult {
    let s = Scheduler::new();
    let page = request(&s, 1, &[1, 2, 3]).ok_or("missing page")?;
    s.restrict(&[2, 3]);
    assert!(s.current(page.batch));
    assert!(complete(&s, page.batch, page.ids.into()).is_none());
    let (image, slot) = take_slot(&s, Instant::now()).ok_or("missing image")?;
    assert_eq!(image, 2);
    s.restrict(&[2]);
    assert_eq!(take(&s), None);
    s.finished(slot);
    let wider = request(&s, 1, &[1, 3]).ok_or("missing expansion")?;
    assert!(complete(&s, wider.batch, wider.ids.into()).is_none());
    assert_eq!(take(&s), Some(1));
    assert_eq!(take(&s), Some(3));
    Ok(())
}

#[test]
fn narrowed_search_trims_waiting_discovery_in_place() -> TestResult {
    let s = Scheduler::new();
    let old = request(&s, 1, &[1]).ok_or("missing old page")?;
    assert!(request(&s, 2, &[3, 4, 5]).is_none());
    s.restrict(&[4]);
    let latest = complete(&s, old.batch, old.ids.into()).ok_or("missing latest page")?;
    assert_eq!(latest.ids, [4]);
    assert!(s.current(latest.batch));
    Ok(())
}

#[test]
fn an_answer_that_never_comes_holds_up_previews_only_for_a_while() -> TestResult {
    let s = Scheduler::new();
    let start = Instant::now();
    let lost = request_at(&s, 1, &[1], start).ok_or("missing first page")?;
    assert!(request_at(&s, 2, &[2], start + LEASE / 2).is_none());
    let later = start + LEASE;
    let page = request_at(&s, 3, &[3, 4, 5], later).ok_or("missing later page")?;
    // The lost answer arrives after all, but its slot has a new owner.
    assert!(complete(&s, lost.batch, lost.ids.into()).is_none());
    assert_eq!(take_slot(&s, later), None);
    assert!(s.complete(page.batch, page.ids.into(), later).is_none());
    let (_, overdue) = take_slot(&s, later).ok_or("missing image")?;
    assert!(take_slot(&s, later).is_some_and(|(id, _)| id == 4));
    assert_eq!(take_slot(&s, later + LEASE / 2), None);
    assert!(take_slot(&s, later + LEASE).is_some_and(|(id, _)| id == 5));
    s.finished(overdue);
    let queue = s.queue.lock().map_err(|_| "poisoned")?;
    assert_eq!(queue.active.len(), 1);
    Ok(())
}
