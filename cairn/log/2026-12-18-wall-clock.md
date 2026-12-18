---
cairn: log
change: wall-clock
landed: 2026-12-18
---

# The wall clock is answered

io-time's new `TimeWall` request (io-time cairn/log/2026-12-18-wall-clock.md, after the owner's ruling of 2026-12-18 in io-free cairn/changes/family-migration/proposal.md) is answered here. No change folder: the ruling is the owner's, recorded in io-free.

- `TimeHostStd::wall` reads `SystemTime::now().duration_since(UNIX_EPOCH)`, `Duration::ZERO` when the system clock reads before the epoch, as io-time rules; the `Time` group's `Serve` answers `TimeYield::Wall` with it.
- Cargo.toml patches io-time by path (`../io-time`) until io-time's commit is pushed; the relock then goes back to the git pin.
- Tests: tests/time.rs gains the_wall_clock_reads_the_system_clock (the host's method, past 2026-01-01 and moving with the system clock) and a_coroutine_reads_the_wall_clock_through_the_module (an `app!` run, two reads around a 10 ms sleep). tests/allocations.rs reads the wall clock in its nap, so a wall read is also checked to allocate nothing.

Counts per binary, before and after: lib 0 to 0, allocations 2 to 2, readme 1 to 1, time 8 to 10.
