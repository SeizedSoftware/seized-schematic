//! The HTTP listener every server inside the program shares (ADR-0223): the MCP server, remote
//! control, the browser renderer of form pages and the web configurator.
//!
//! The application's state lives on one thread, which must never wait for a stranger's
//! connection: a program that connects and stays silent would freeze the window. So threads
//! accept connections and read the requests, within limits of time, size and number, and the
//! application takes whole requests from a queue between two frames, in the order they
//! arrived. It writes the answer itself.

use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, mpsc};
use std::time::{Duration, Instant};

use crate::web_config::{Request, read_request};

/// How long a client has to send its whole request.
const READ_TIME: Duration = Duration::from_secs(10);
/// How long the application waits for a client that does not take its answer.
const WRITE_TIME: Duration = Duration::from_secs(5);
/// Connections being read or waiting to be answered; further ones are closed at once.
const CONNECTIONS: usize = 32;

/// Wakes the window when a request has arrived, so that it is answered with the next frame
/// rather than when the window happens to draw again. Without a window it does nothing.
#[derive(Clone, Default)]
pub struct Wake(Arc<OnceLock<egui::Context>>);

impl Wake {
    /// The window to wake; the first one stays.
    pub fn set(&self, ctx: &egui::Context) {
        self.0.get_or_init(|| ctx.clone());
    }

    pub fn wake(&self) {
        if let Some(ctx) = self.0.get() {
            ctx.request_repaint();
        }
    }
}

/// A request that arrived, and the connection its answer goes to.
pub struct Incoming {
    pub request: Result<Request, String>,
    pub stream: TcpStream,
    /// Whether the client runs on this computer.
    pub local: bool,
    /// Its place among [`CONNECTIONS`], free again once it is answered.
    _place: Place,
}

struct Place(Arc<AtomicUsize>);

impl Place {
    fn take(taken: &Arc<AtomicUsize>) -> Option<Place> {
        let place = Place(Arc::clone(taken));
        (taken.fetch_add(1, Ordering::SeqCst) < CONNECTIONS).then_some(place)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A listening port; it is closed when this is dropped.
pub struct Listener {
    pub address: SocketAddr,
    requests: mpsc::Receiver<Incoming>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Listener {
    pub fn bind(address: impl ToSocketAddrs, wake: Wake) -> std::io::Result<Listener> {
        Self::with_read_time(address, wake, READ_TIME)
    }

    fn with_read_time(
        address: impl ToSocketAddrs,
        wake: Wake,
        read_time: Duration,
    ) -> std::io::Result<Listener> {
        let listener = TcpListener::bind(address)?;
        let address = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let (send, requests) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name(format!("listener {}", address.port()))
            .spawn({
                let stop = Arc::clone(&stop);
                move || accept(&listener, &stop, &send, &wake, read_time)
            })?;
        Ok(Listener {
            address,
            requests,
            stop,
            thread: Some(thread),
        })
    }

    /// The next request that has arrived, if any.
    pub fn next(&self) -> Option<Incoming> {
        self.requests.try_recv().ok()
    }

    /// The next request, if it comes within `time`.
    pub fn next_within(&self, time: Duration) -> Option<Incoming> {
        self.requests.recv_timeout(time).ok()
    }

    /// The next request, waiting for it; none once the listener has ended.
    pub fn wait(&self) -> Option<Incoming> {
        self.requests.recv().ok()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The thread waits in `accept`: a connection of our own ends that, and with it the port
        // is free when this returns.
        let ip = match self.address.ip() {
            IpAddr::V4(ip) if ip.is_unspecified() => Ipv4Addr::LOCALHOST.into(),
            IpAddr::V6(ip) if ip.is_unspecified() => Ipv6Addr::LOCALHOST.into(),
            ip => ip,
        };
        let own = SocketAddr::new(ip, self.address.port());
        if TcpStream::connect_timeout(&own, Duration::from_secs(1)).is_ok()
            && let Some(t) = self.thread.take()
        {
            let _ = t.join();
        }
    }
}

fn accept(
    listener: &TcpListener,
    stop: &AtomicBool,
    send: &mpsc::Sender<Incoming>,
    wake: &Wake,
    read_time: Duration,
) {
    let taken = Arc::new(AtomicUsize::new(0));
    loop {
        let connection = listener.accept();
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok((stream, peer)) = connection else {
            // Out of file handles, for one: it passes, and must not keep a processor busy.
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let Some(place) = Place::take(&taken) else {
            continue;
        };
        let (send, wake) = (send.clone(), wake.clone());
        // Without a thread to read it, the connection is closed.
        let _ = std::thread::Builder::new()
            .name("request".into())
            .spawn(move || {
                let request = read_request(&mut Timed {
                    stream: &stream,
                    until: Instant::now() + read_time,
                });
                let _ = stream.set_read_timeout(None);
                // Also by the address of its own network card.
                let local = peer.ip().to_canonical().is_loopback()
                    || stream.local_addr().is_ok_and(|a| a.ip() == peer.ip());
                let _ = stream.set_write_timeout(Some(WRITE_TIME));
                let sent = send.send(Incoming {
                    request,
                    stream,
                    local,
                    _place: place,
                });
                if sent.is_ok() {
                    wake.wake();
                }
            });
    }
}

/// Reads until a point in time: a client sending a byte now and then gains nothing by it.
struct Timed<'a> {
    stream: &'a TcpStream,
    until: Instant,
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn connect(l: &Listener) -> TcpStream {
        TcpStream::connect(l.address).unwrap()
    }

    #[test]
    fn a_silent_or_dribbling_client_holds_up_nobody() {
        let l =
            Listener::with_read_time("127.0.0.1:0", Wake::default(), Duration::from_millis(400))
                .unwrap();
        let _silent = connect(&l);
        let mut dribbling = connect(&l);
        let dribble = std::thread::spawn(move || {
            for _ in 0..40 {
                if dribbling.write_all(b"G").is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let mut good = connect(&l);
        write!(good, "GET /ping HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        // Connected last, answered first.
        let first = l.wait().unwrap();
        assert!(first.local);
        assert_eq!(first.request.unwrap().path, "/ping");
        // The other two are given up, the dribbling one although it never paused for long.
        let started = Instant::now();
        assert!(l.wait().unwrap().request.is_err());
        assert!(l.wait().unwrap().request.is_err());
        assert!(started.elapsed() < Duration::from_millis(1500));
        dribble.join().unwrap();
    }

    #[test]
    fn connections_are_limited_and_the_port_is_free_after_use() {
        let l = Listener::bind("127.0.0.1:0", Wake::default()).unwrap();
        let address = l.address;
        let _held: Vec<TcpStream> = (0..CONNECTIONS).map(|_| connect(&l)).collect();
        let mut over = connect(&l);
        over.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        // Closed at once, on some systems with a reset.
        assert!(matches!(over.read(&mut [0; 1]), Ok(0) | Err(_)));
        assert!(l.next().is_none());
        drop(l);
        Listener::bind(address, Wake::default()).unwrap();
    }
}
