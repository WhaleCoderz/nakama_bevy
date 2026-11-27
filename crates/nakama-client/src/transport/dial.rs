//! Dials a resolved address list with a light Happy Eyeballs (RFC 8305).

use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::TcpStream;

/// How long one connection attempt runs alone before the next one starts:
/// the Connection Attempt Delay of RFC 8305 §5, at its recommended 250 ms.
pub(crate) const CONNECTION_ATTEMPT_DELAY: Duration = Duration::from_millis(250);

/// Returns the first TCP connection that opens to any of `addrs`. It races
/// them in [`interleave`] order, as [`race`] describes, so an address that
/// drops packets cannot hold up the next one. The caller bounds the whole
/// dial with its own timeout.
pub(crate) async fn connect(addrs: &[SocketAddr]) -> io::Result<TcpStream> {
    race(interleave(addrs), TcpStream::connect).await
}

/// Orders `addrs` by alternating address family, starting with the family
/// of the first address, and keeps the resolver's order within each family
/// (RFC 8305 §4).
fn interleave(addrs: &[SocketAddr]) -> Vec<SocketAddr> {
    let Some(first) = addrs.first() else {
        return Vec::new();
    };
    let (preferred, other): (Vec<SocketAddr>, Vec<SocketAddr>) = addrs
        .iter()
        .partition(|addr| addr.is_ipv4() == first.is_ipv4());
    let rounds = preferred.len().max(other.len());
    (0..rounds)
        .flat_map(|i| preferred.get(i).into_iter().chain(other.get(i)))
        .copied()
        .collect()
}

/// Dials `addrs` in order: the first at once, and each next one when the
/// previous attempt fails or after [`CONNECTION_ATTEMPT_DELAY`], whichever
/// comes first. The first attempt to connect wins, and dropping the rest
/// cancels them. When every attempt fails, the error is the one from the
/// attempt that failed last.
async fn race<T, Fut>(addrs: Vec<SocketAddr>, dial: impl Fn(SocketAddr) -> Fut) -> io::Result<T>
where
    Fut: Future<Output = io::Result<T>>,
{
    let mut waiting = addrs.into_iter();
    let mut attempts = FuturesUnordered::new();
    let mut last_error = io::Error::new(
        io::ErrorKind::InvalidInput,
        "could not resolve to any address",
    );
    loop {
        attempts.extend(waiting.next().map(&dial));
        let finished = if waiting.as_slice().is_empty() {
            attempts.next().await
        } else {
            tokio::select! {
                // An attempt that ends at the same instant counts first.
                biased;
                finished = attempts.next() => finished,
                () = tokio::time::sleep(CONNECTION_ATTEMPT_DELAY) => continue,
            }
        };
        match finished {
            Some(Ok(conn)) => return Ok(conn),
            Some(Err(error)) => last_error = error,
            None => return Err(last_error),
        }
    }
}

#[cfg(test)]
#[path = "dial_tests.rs"]
mod tests;
