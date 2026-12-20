//! # Time
//!
//! `TimeHostStd`: a monotonic clock from the host's creation, the system's
//! wall clock, sleeps run to their end or interrupted by a flag raised
//! from another thread, and a coroutine answered by the module on a
//! catalogue.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use io_free::{app, io::Io, run::Run};
use io_time::{TimeAsk, TimeInterrupted};
use io_time_std::TimeHostStd;

app! {
    time: io_time_std;
}

#[test]
fn the_clock_never_goes_back() {
    let host = TimeHostStd::new();
    let first = host.now();

    host.sleep(Duration::from_millis(20)).unwrap();
    let second = host.now();
    assert!(second >= first + Duration::from_millis(20));
}

#[test]
fn two_hosts_share_one_clock() {
    let first = TimeHostStd::new();
    thread::sleep(Duration::from_millis(20));
    let second = TimeHostStd::default();

    let before = io_time_std::now();
    let a = first.now();
    let b = second.now();

    assert!(a >= before && b >= before, "{before:?} {a:?} {b:?}");
    assert!(a.abs_diff(b) < Duration::from_millis(5), "{a:?} {b:?}");
}

/// The wall clock reads the system's, past 2026-01-01, and moves on with
/// it.
#[test]
fn the_wall_clock_reads_the_system_clock() {
    let host = TimeHostStd::new();
    let first = host.wall();
    assert!(first > Duration::from_secs(1_767_225_600), "{first:?}");

    let system = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let second = host.wall();
    assert!(second >= system, "{second:?} before {system:?}");
}

#[test]
fn a_plain_sleep_runs_to_its_end() {
    let host = TimeHostStd::default();
    let start = Instant::now();

    host.sleep(Duration::from_millis(30)).unwrap();
    host.sleep(Duration::ZERO).unwrap();

    assert!(start.elapsed() >= Duration::from_millis(30));
}

#[test]
fn a_sleep_is_interrupted_by_its_flag() {
    let flag = Arc::new(AtomicBool::new(false));
    let host = TimeHostStd::interruptible(flag.clone(), Duration::from_millis(5));

    host.sleep(Duration::from_millis(10)).unwrap();

    let raiser = thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        flag.store(true, Ordering::SeqCst);
    });

    let start = Instant::now();
    assert_eq!(host.sleep(Duration::MAX), Err(TimeInterrupted));
    assert!(start.elapsed() < Duration::from_secs(5));
    raiser.join().unwrap();

    let start = Instant::now();
    assert_eq!(host.sleep(Duration::from_secs(60)), Err(TimeInterrupted));
    assert_eq!(host.sleep(Duration::ZERO), Err(TimeInterrupted));
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_zero_poll_still_sleeps_in_steps() {
    let flag = Arc::new(AtomicBool::new(false));
    let host = TimeHostStd::interruptible(flag, Duration::ZERO);
    let start = Instant::now();

    host.sleep(Duration::from_millis(15)).unwrap();

    assert!(start.elapsed() >= Duration::from_millis(15));
}

/// Each step of an interruptible sleep oversleeps a little (about 50 µs
/// on Linux); a sleep counting its steps down added them up, 2 s in steps
/// of 1 ms lasting about 2.1 s. One sleeping to a deadline oversleeps
/// once.
#[test]
fn an_interruptible_sleep_keeps_to_its_deadline() {
    let flag = Arc::new(AtomicBool::new(false));
    let host = TimeHostStd::interruptible(flag, Duration::from_millis(1));
    let start = Instant::now();

    host.sleep(Duration::from_secs(2)).unwrap();

    let took = start.elapsed();
    assert!(took >= Duration::from_secs(2), "{took:?}");
    assert!(took < Duration::from_millis(2050), "{took:?}");
}

#[test]
fn a_coroutine_is_answered_by_the_module() {
    let mut app = App::new(&());

    let output = app.run(|io| async move {
        let before = io.now().await;
        io.sleep(Duration::from_millis(10)).await?;
        let after = io.now().await;
        Ok::<_, TimeInterrupted>(after - before)
    });

    assert!(output.unwrap() >= Duration::from_millis(10));
}

/// The module answers the wall clock when the coroutine asks it: two reads
/// around a sleep are as far apart as the sleep at least.
#[test]
fn a_coroutine_reads_the_wall_clock_through_the_module() {
    let mut app = App::new(&());

    let (before, after) = app
        .run(|io| async move {
            let before = io.wall().await;
            io.sleep(Duration::from_millis(10)).await?;
            Ok::<_, TimeInterrupted>((before, io.wall().await))
        })
        .unwrap();

    assert!(before > Duration::from_secs(1_767_225_600), "{before:?}");
    assert!(after >= before + Duration::from_millis(10), "{after:?}");
}

/// An application replaces the module its `App` built to interrupt its
/// sleeps.
#[test]
fn a_catalogue_takes_an_interruptible_module() {
    let flag = Arc::new(AtomicBool::new(true));
    let mut app = App::new(&());
    app.modules.time = TimeHostStd::interruptible(flag, Duration::from_millis(1));

    let slept = app.run(|io| io.sleep(Duration::MAX));

    assert_eq!(slept, Err(TimeInterrupted));
}

/// One coroutine on two `App`s of the catalogue, one keeping the module it
/// built, the other with it replaced in its slot: each answers through its
/// own module.
#[test]
fn a_replaced_module_answers_in_its_slot() {
    let nap = |io: Io<AppVocab>| io.sleep(Duration::from_millis(1));

    let mut plain = App::new(&());
    let mut replaced = App::new(&());
    let flag = Arc::new(AtomicBool::new(true));
    replaced.modules.time = TimeHostStd::interruptible(flag, Duration::from_millis(1));

    assert_eq!(plain.run(nap), Ok(()));
    assert_eq!(replaced.run(nap), Err(TimeInterrupted));
}
