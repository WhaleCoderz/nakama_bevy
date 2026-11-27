//! Tests of the address race. They drive `race` with a fake dialer under a
//! paused clock, so every start time is exact. Real sockets are not used
//! here: a paused clock can jump past I/O still in flight.

use super::*;
use std::net::Ipv6Addr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::time::Instant;

fn v4(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}

fn v6(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv6Addr::LOCALHOST, port))
}

/// What the fake dialer does for one address.
#[derive(Clone, Copy)]
enum Plan {
    /// Never answers, like a black-holed address.
    Hang,
    /// Fails this many milliseconds after it starts.
    Fail(u64),
    /// Connects this many milliseconds after it starts.
    Open(u64),
}

/// Counts the hanging attempts that were dropped.
struct DropCount(Arc<AtomicUsize>);

impl Drop for DropCount {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

/// What one race did: the winning port or the error, each start as
/// (port, milliseconds after the race began), when it ended, and how many
/// hanging attempts were dropped.
struct Run {
    result: io::Result<u16>,
    starts: Vec<(u16, u128)>,
    elapsed_ms: u128,
    hangs_dropped: usize,
}

async fn play(plan: Plan, port: u16, dropped: Option<DropCount>) -> io::Result<u16> {
    let _dropped = dropped;
    match plan {
        Plan::Hang => std::future::pending::<io::Result<u16>>().await,
        Plan::Fail(ms) => {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            Err(io::Error::other(format!("port {port}")))
        }
        Plan::Open(ms) => {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            Ok(port)
        }
    }
}

/// Races `plans` in the given order with the fake dialer.
async fn run(plans: &[(SocketAddr, Plan)]) -> Run {
    let origin = Instant::now();
    let starts = Mutex::new(Vec::new());
    let dropped = Arc::new(AtomicUsize::new(0));
    let dial = |addr: SocketAddr| {
        let at = origin.elapsed().as_millis();
        starts.lock().unwrap().push((addr.port(), at));
        let (_, plan) = *plans.iter().find(|(a, _)| *a == addr).unwrap();
        let count = matches!(plan, Plan::Hang).then(|| DropCount(Arc::clone(&dropped)));
        play(plan, addr.port(), count)
    };
    let addrs = plans.iter().map(|(addr, _)| *addr).collect();
    let result = race(addrs, dial).await;
    Run {
        result,
        starts: starts.into_inner().unwrap(),
        elapsed_ms: origin.elapsed().as_millis(),
        hangs_dropped: dropped.load(Ordering::Relaxed),
    }
}

#[test]
fn interleave_alternates_families_from_the_first_resolved() {
    let resolved = [v6(1), v6(2), v6(3), v4(4), v4(5)];
    assert_eq!(interleave(&resolved), [v6(1), v4(4), v6(2), v4(5), v6(3)]);
    let resolved = [v4(1), v4(2), v6(3)];
    assert_eq!(interleave(&resolved), [v4(1), v6(3), v4(2)]);
    assert!(interleave(&[]).is_empty());
}

#[tokio::test(start_paused = true)]
async fn hanging_attempt_is_raced_after_the_delay() {
    let run = run(&[(v4(1), Plan::Hang), (v4(2), Plan::Open(0))]).await;
    assert_eq!(run.result.unwrap(), 2);
    assert_eq!(run.starts, [(1, 0), (2, 250)]);
    assert_eq!(run.elapsed_ms, CONNECTION_ATTEMPT_DELAY.as_millis());
    assert_eq!(run.hangs_dropped, 1, "the losing attempt is dropped");
}

#[tokio::test(start_paused = true)]
async fn failed_attempt_starts_the_next_at_once() {
    let run = run(&[(v4(1), Plan::Fail(10)), (v4(2), Plan::Open(0))]).await;
    assert_eq!(run.result.unwrap(), 2);
    assert_eq!(run.starts, [(1, 0), (2, 10)]);
}

/// The second attempt connects while the first still hangs; the third,
/// due at 500 ms, never starts.
#[tokio::test(start_paused = true)]
async fn first_to_connect_wins() {
    let plans = [
        (v4(1), Plan::Hang),
        (v4(2), Plan::Open(100)),
        (v4(3), Plan::Open(0)),
    ];
    let run = run(&plans).await;
    assert_eq!(run.result.unwrap(), 2);
    assert_eq!(run.starts, [(1, 0), (2, 250)]);
    assert_eq!(run.elapsed_ms, 350);
    assert_eq!(run.hangs_dropped, 1);
}

#[tokio::test(start_paused = true)]
async fn every_attempt_failing_returns_the_last_error() {
    let run = run(&[(v4(1), Plan::Fail(10)), (v4(2), Plan::Fail(10))]).await;
    assert_eq!(run.result.unwrap_err().to_string(), "port 2");
    assert_eq!(run.starts, [(1, 0), (2, 10)]);
}

/// Attempts overlap, so "last" means the attempt that failed last: here
/// the first, at 300 ms, after the second failed at 260 ms.
#[tokio::test(start_paused = true)]
async fn last_error_is_from_the_attempt_that_failed_last() {
    let run = run(&[(v4(1), Plan::Fail(300)), (v4(2), Plan::Fail(10))]).await;
    assert_eq!(run.result.unwrap_err().to_string(), "port 1");
    assert_eq!(run.starts, [(1, 0), (2, 250)]);
    assert_eq!(run.elapsed_ms, 300);
}

#[tokio::test(start_paused = true)]
async fn no_address_is_an_error() {
    let run = run(&[]).await;
    let error = run.result.unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert!(run.starts.is_empty());
}
