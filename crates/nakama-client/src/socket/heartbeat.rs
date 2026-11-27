//! The heartbeat's clock, after nakama-cpp `NRtClient::heartbeat`. A ping goes
//! out once a full interval passes with nothing sent and no request awaiting
//! its reply. A ping whose pong does not arrive within the next interval means
//! the connection is dead, whether or not requests are pending.

use std::collections::VecDeque;
use std::time::Duration;
use tokio::time::Instant;

/// The close reason of a heartbeat failure, as in nakama-cpp.
pub(super) const FAILURE_REASON: &str = "Heartbeat failure";

/// Far enough ahead to mean "never" without overflowing `Instant`. Tokio uses
/// the same bound for its own far-future timers.
const NEVER: Duration = Duration::from_secs(86_400 * 365 * 30);

/// When the next heartbeat ping is due, and which pings await their pong.
pub(super) struct Heartbeat {
    /// Idle time before a ping; `None` sends no heartbeat pings.
    interval: Option<Duration>,
    /// How long any ping, heartbeat or explicit, waits for its pong.
    pong_wait: Duration,
    /// When the last frame was written. This is the idle clock.
    last_sent: Instant,
    /// Pings awaiting their pong, with their deadlines, in sending order.
    /// They all wait `pong_wait`, so this is also deadline order.
    pings: VecDeque<(Instant, String)>,
}

impl Heartbeat {
    /// Starts the idle clock now. A ping waits `interval` for its pong, or
    /// `request_timeout` when the heartbeat is off. A zero `interval` turns
    /// it off: it would ping at once and give each pong no time at all.
    pub(super) fn new(interval: Option<Duration>, request_timeout: Duration) -> Heartbeat {
        let interval = interval.filter(|wait| !wait.is_zero());
        Heartbeat {
            interval,
            pong_wait: interval.unwrap_or(request_timeout),
            last_sent: Instant::now(),
            pings: VecDeque::new(),
        }
    }

    /// Restarts the idle clock, because a frame was just written.
    pub(super) fn sent(&mut self) {
        self.last_sent = Instant::now();
    }

    /// Starts waiting for the pong of the ping sent under `cid`.
    pub(super) fn ping_sent(&mut self, cid: String) {
        self.pings
            .push_back((after(Instant::now(), self.pong_wait), cid));
    }

    /// Stops waiting for a pong under `cid`. Any reply counts, even an error:
    /// the server answered.
    pub(super) fn answered(&mut self, cid: &str) {
        if let Some(index) = self.pings.iter().position(|(_, ping)| ping == cid) {
            self.pings.remove(index);
        }
    }

    /// Whether a ping still awaits its pong.
    pub(super) fn is_awaiting_pong(&self) -> bool {
        !self.pings.is_empty()
    }

    /// Whether the oldest ping's pong is past its deadline.
    pub(super) fn is_pong_overdue(&self) -> bool {
        let now = Instant::now();
        self.pings
            .front()
            .is_some_and(|(deadline, _)| *deadline <= now)
    }

    /// When the heartbeat next needs the driver, in nakama-cpp's order:
    /// 1. While a ping awaits its pong, the pong's deadline. No other ping
    ///    goes out, and pending requests do not postpone the deadline.
    /// 2. While `requests_pending`, never. As in nakama-cpp, a pending request
    ///    may mean a bulk transfer the ping would queue behind, so its reply
    ///    or its timeout stands in for the heartbeat.
    /// 3. Otherwise, the end of the idle interval, if the heartbeat is on.
    ///    Idleness counts from the last send, so it can already be over.
    pub(super) fn next_wake(&self, requests_pending: bool) -> Option<Instant> {
        if let Some((deadline, _)) = self.pings.front() {
            return Some(*deadline);
        }
        if requests_pending {
            return None;
        }
        let interval = self.interval?;
        Some(after(self.last_sent, interval))
    }
}

/// `wait` after `start`, capped at [`NEVER`] so a huge configured duration
/// cannot overflow `Instant` and panic the driver. Every deadline built from
/// a configured duration goes through here.
pub(super) fn after(start: Instant, wait: Duration) -> Instant {
    start + wait.min(NEVER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huge_durations_do_not_overflow() {
        let mut heartbeat = Heartbeat::new(Some(Duration::MAX), Duration::MAX);
        assert!(heartbeat.next_wake(false).is_some());
        heartbeat.ping_sent("1".into());
        assert!(heartbeat.next_wake(false).is_some());
    }

    #[test]
    fn pending_requests_hold_the_idle_ping_but_not_the_pong_deadline() {
        let mut heartbeat = Heartbeat::new(Some(Duration::from_secs(5)), Duration::from_secs(15));
        assert!(heartbeat.next_wake(false).is_some());
        assert_eq!(heartbeat.next_wake(true), None);
        heartbeat.ping_sent("1".into());
        assert!(heartbeat.next_wake(true).is_some());
    }

    #[test]
    fn any_reply_under_the_cid_ends_the_wait() {
        let mut heartbeat = Heartbeat::new(None, Duration::from_secs(1));
        assert_eq!(heartbeat.next_wake(false), None);
        heartbeat.ping_sent("1".into());
        heartbeat.ping_sent("2".into());
        heartbeat.answered("1");
        heartbeat.answered("9");
        assert!(heartbeat.is_awaiting_pong());
        heartbeat.answered("2");
        assert!(!heartbeat.is_awaiting_pong());
        assert_eq!(heartbeat.next_wake(false), None);
    }
}
