#![cfg_attr(docsrs, feature(doc_cfg))]

//! # io-time-std
//!
//! The blocking std host of the [io-time] requests: [`TimeHostStd`], the
//! time module of an [io-free] application's catalogue, answering the
//! clock ([`TimeNow`]) with a monotonic `Instant`, the wall clock
//! ([`TimeWall`]) with `SystemTime`, and the sleep ([`TimeSleep`]) with
//! `thread::sleep`, a sleep another thread may interrupt through a shared
//! flag.
//!
//! The crate root is the module an application names in its catalogue: it
//! exports [`Module`] and [`Slot`], so a line reads
//!
//! ```rust,ignore
//! use io_free::app;
//!
//! app! {
//!     time: io_time_std;
//! }
//! ```
//!
//! ## The clock
//!
//! [`TimeHostStd::now`] answers [`now`]: the time since the process's clock
//! origin, one `Instant` shared by every host of the process, fixed when the
//! first host is created or the clock is first read. Only differences
//! between two answers mean something, as io-time says; a host of another
//! crate reading [`now`] (io-net-std, for the deadline of a wait) agrees with
//! this one to the nanosecond.
//!
//! [`TimeHostStd::wall`] answers the system's wall clock since the Unix
//! epoch, read at each request, [`Duration::ZERO`] when the system clock
//! reads before the epoch.
//!
//! ## Interruptible sleeps
//!
//! The module `App::new` builds sleeps to the end. An application wanting
//! its sleeps interruptible (a watch winding down) replaces it with one of
//! [`TimeHostStd::interruptible`]: a sleep then looks at the flag every
//! poll and answers [`TimeInterrupted`] once it is raised, sleeping to a
//! deadline so the steps' oversleep never adds up.
//!
//! ## Other hosts
//!
//! The clock and the sleep are public methods of the host, so a host of
//! another runtime builds on them: it reads the same clock, and sleeps on
//! its own timer.
//!
//! [io-free]: https://docs.rs/io-free
//! [io-time]: https://docs.rs/io-time

use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use io_free::{
    app::{self, Serve},
    buffer::HostBuffers,
    pump::Answer,
    vocab::Yields,
};
use io_time::{Time, TimeInterrupted, TimeIo, TimeNow, TimeSleep, TimeSlot, TimeWall, TimeYield};
use log::trace;

/// The shortest step between two looks at the interruption flag.
const TIME_MIN_POLL: Duration = Duration::from_millis(1);

static TIME_ORIGIN: OnceLock<Instant> = OnceLock::new();

/// The time since the process's clock origin, on a monotonic clock.
///
/// The origin is one `Instant` for the whole process, fixed by the first
/// call or the first host created. Every host reading it, this crate's and
/// the net host's (a wait's deadline is on this clock), agrees.
pub fn now() -> Duration {
    TIME_ORIGIN.get_or_init(Instant::now).elapsed()
}

/// The clock and the sleeps of an application's coroutines.
#[derive(Clone, Debug)]
pub struct TimeHostStd {
    interrupt: Option<(Arc<AtomicBool>, Duration)>,
}

impl TimeHostStd {
    /// Creates a host on the process's clock, fixing its origin if this is
    /// the first.
    pub fn new() -> Self {
        now();
        Self { interrupt: None }
    }

    /// Creates a host whose sleeps stop at [`TimeInterrupted`] once `flag`
    /// is raised, looked at every `poll` (1 ms at least).
    pub fn interruptible(flag: Arc<AtomicBool>, poll: Duration) -> Self {
        now();

        Self {
            interrupt: Some((flag, poll.max(TIME_MIN_POLL))),
        }
    }

    /// The time since the process's clock origin, as [`now`].
    pub fn now(&self) -> Duration {
        now()
    }

    /// The system's wall clock: the time since the Unix epoch,
    /// [`Duration::ZERO`] when the clock reads before it.
    pub fn wall(&self) -> Duration {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
    }

    /// Sleeps `duration`, unless the interruption flag is raised.
    ///
    /// Any duration is taken, [`Duration::MAX`] included. An interruptible
    /// sleep steps to a deadline, so the oversleep of each step never adds
    /// up.
    pub fn sleep(&self, duration: Duration) -> Result<(), TimeInterrupted> {
        trace!("sleep {duration:?}");

        let Some((flag, poll)) = &self.interrupt else {
            thread::sleep(duration);
            return Ok(());
        };

        let deadline = Instant::now().checked_add(duration);
        let mut left = duration;

        loop {
            if flag.load(Ordering::SeqCst) {
                trace!("sleep interrupted");
                return Err(TimeInterrupted);
            }

            if let Some(deadline) = deadline {
                left = deadline.saturating_duration_since(Instant::now());
            }

            if left.is_zero() {
                return Ok(());
            }

            let step = left.min(*poll);
            thread::sleep(step);

            if deadline.is_none() {
                left -= step;
            }
        }
    }
}

impl Default for TimeHostStd {
    fn default() -> Self {
        Self::new()
    }
}

/// Built from nothing, its clock starting then, its sleeps uninterruptible.
impl app::Module<'_> for TimeHostStd {
    type Vocab = Time;
    type View = ();

    fn new((): ()) -> Self {
        Self::new()
    }
}

/// Serves io-time's [`Time`] group with [`TimeHostStd::now`],
/// [`TimeHostStd::wall`] and [`TimeHostStd::sleep`].
impl<V: TimeIo + Yields<TimeWall>> Serve<Time, V> for TimeHostStd {
    fn serve<B: HostBuffers>(&mut self, ask: TimeYield, answer: Answer<'_, V, B>) {
        match ask {
            TimeYield::Now(()) => answer.reply(<V as Yields<TimeNow>>::reply(self.now())),
            TimeYield::Wall(()) => answer.reply(<V as Yields<TimeWall>>::reply(self.wall())),
            TimeYield::Sleep(duration) => {
                answer.reply(<V as Yields<TimeSleep>>::reply(self.sleep(duration)));
            }
        }
    }
}

/// The module `app!` reads.
pub type Module<'a> = TimeHostStd;

/// Its slot.
pub type Slot = TimeSlot;
