//! A connection pool for data sources (T11.25, ADR-0183; spec ECM-026, ECA-025): connections
//! are made on demand up to a maximum, in steps of the growth increment, handed out one caller
//! at a time, returned when the caller is done, and closed when idle or old for too long. A
//! caller asking while every connection is in use waits until one is returned.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// The pool's settings (ECA-025), with the spec's defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub initial: usize,
    pub minimum: usize,
    pub maximum: usize,
    pub increment: usize,
    pub max_idle: Duration,
    /// Zero: connections are never too old.
    pub max_age: Duration,
    /// Zero: try for ever.
    pub attempts: u32,
    pub pause: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            initial: 1,
            minimum: 0,
            maximum: 3,
            increment: 2,
            max_idle: Duration::from_secs(300),
            max_age: Duration::from_secs(28_800),
            attempts: 5,
            pause: Duration::from_millis(1000),
        }
    }
}

struct Idle<C> {
    conn: C,
    made: Instant,
    since: Instant,
}

struct Inner<C> {
    idle: Vec<Idle<C>>,
    /// Connections made and not closed: idle ones and those handed out.
    open: usize,
}

/// A pool of connections of type `C`, made by `connect`.
pub struct Pool<C> {
    settings: Settings,
    connect: Box<dyn Fn() -> Result<C, String> + Send + Sync>,
    inner: Mutex<Inner<C>>,
    returned: Condvar,
}

/// A connection taken from the pool; it goes back when dropped.
pub struct Lease<'p, C> {
    pool: &'p Pool<C>,
    conn: Option<(C, Instant)>,
}

impl<C> Lease<'_, C> {
    /// Closes the connection instead of giving it back: it is broken.
    pub fn discard(mut self) {
        self.conn = None;
        self.pool.inner.lock().expect("the pool's lock").open -= 1;
        // A caller waiting may make a new one now.
        self.pool.returned.notify_one();
    }
}

impl<C> std::ops::Deref for Lease<'_, C> {
    type Target = C;
    fn deref(&self) -> &C {
        &self.conn.as_ref().expect("held until dropped").0
    }
}

impl<C> std::ops::DerefMut for Lease<'_, C> {
    fn deref_mut(&mut self) -> &mut C {
        &mut self.conn.as_mut().expect("held until dropped").0
    }
}

impl<C> Drop for Lease<'_, C> {
    fn drop(&mut self) {
        if let Some((conn, made)) = self.conn.take() {
            let mut g = self.pool.inner.lock().expect("the pool's lock");
            g.idle.push(Idle {
                conn,
                made,
                since: Instant::now(),
            });
            drop(g);
            self.pool.returned.notify_one();
        }
    }
}

impl<C> Pool<C> {
    /// A pool making connections with `connect`; the initial number are made at once (clamped
    /// between the minimum and the maximum).
    pub fn new(
        settings: Settings,
        connect: impl Fn() -> Result<C, String> + Send + Sync + 'static,
    ) -> Result<Pool<C>, String> {
        if settings.maximum == 0 || settings.minimum > settings.maximum {
            return Err("The pool's maximum must be at least 1 and not below its minimum".into());
        }
        let pool = Pool {
            settings,
            connect: Box::new(connect),
            inner: Mutex::new(Inner {
                idle: Vec::new(),
                open: 0,
            }),
            returned: Condvar::new(),
        };
        let first = settings.initial.clamp(settings.minimum, settings.maximum);
        let mut g = pool.inner.lock().expect("the pool's lock");
        for _ in 0..first {
            let c = pool.make()?;
            g.idle.push(Idle {
                conn: c,
                made: Instant::now(),
                since: Instant::now(),
            });
            g.open += 1;
        }
        drop(g);
        Ok(pool)
    }

    /// One connection made, with the configured attempts and pauses.
    fn make(&self) -> Result<C, String> {
        let mut tries = 0u32;
        loop {
            match (self.connect)() {
                Ok(c) => return Ok(c),
                Err(e) => {
                    tries += 1;
                    if self.settings.attempts != 0 && tries >= self.settings.attempts {
                        return Err(format!("{e} (after {tries} attempts)"));
                    }
                    std::thread::sleep(self.settings.pause);
                }
            }
        }
    }

    /// How many connections are open, idle and handed out.
    pub fn open(&self) -> usize {
        self.inner.lock().expect("the pool's lock").open
    }

    /// A connection: an idle one, else new ones by the growth increment while below the
    /// maximum, else the next one returned.
    pub fn get(&self) -> Result<Lease<'_, C>, String> {
        let mut g = self.inner.lock().expect("the pool's lock");
        loop {
            let now = Instant::now();
            // Close what has been idle or alive for too long, keeping the minimum.
            let s = self.settings;
            let mut k = 0;
            while k < g.idle.len() {
                let i = &g.idle[k];
                let stale = now.duration_since(i.since) > s.max_idle
                    || (!s.max_age.is_zero() && now.duration_since(i.made) > s.max_age);
                if stale && g.open > s.minimum {
                    g.idle.swap_remove(k);
                    g.open -= 1;
                } else {
                    k += 1;
                }
            }
            if let Some(i) = g.idle.pop() {
                return Ok(Lease {
                    pool: self,
                    conn: Some((i.conn, i.made)),
                });
            }
            if g.open < s.maximum {
                let grow = s.increment.max(1).min(s.maximum - g.open);
                // Reserve the places before making the connections without the lock.
                g.open += grow;
                drop(g);
                let mut made = Vec::with_capacity(grow);
                let mut failure = None;
                for _ in 0..grow {
                    match self.make() {
                        Ok(c) => made.push(c),
                        Err(e) => {
                            failure = Some(e);
                            break;
                        }
                    }
                }
                g = self.inner.lock().expect("the pool's lock");
                g.open -= grow - made.len();
                let mine = made.pop();
                for c in made {
                    g.idle.push(Idle {
                        conn: c,
                        made: now,
                        since: now,
                    });
                }
                match (mine, failure) {
                    (Some(c), _) => {
                        drop(g);
                        self.returned.notify_all();
                        return Ok(Lease {
                            pool: self,
                            conn: Some((c, now)),
                        });
                    }
                    (None, Some(e)) => return Err(e),
                    (None, None) => continue,
                }
            }
            g = self.returned.wait(g).expect("the pool's lock");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn a_fourth_concurrent_caller_waits_at_the_maximum_of_three() {
        // ECM-026 AC, ECA-025 AC.
        let made = Arc::new(AtomicUsize::new(0));
        let m = made.clone();
        let pool = Arc::new(
            Pool::new(Settings::default(), move || {
                Ok(m.fetch_add(1, Ordering::SeqCst))
            })
            .unwrap(),
        );
        assert_eq!(pool.open(), 1, "the initial size");
        let a = pool.get().unwrap();
        // The second caller finds none idle and grows by the increment: two more.
        let b = pool.get().unwrap();
        assert_eq!(pool.open(), 3);
        let c = pool.get().unwrap();
        assert_eq!(pool.open(), 3, "the maximum");
        // The fourth waits until one comes back.
        let (tx, rx) = std::sync::mpsc::channel();
        let p = pool.clone();
        let waiter = std::thread::spawn(move || {
            let d = p.get().unwrap();
            tx.send(*d).unwrap();
        });
        assert!(
            rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "still waiting"
        );
        let returned = *b;
        drop(b);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), returned);
        waiter.join().unwrap();
        assert_eq!(made.load(Ordering::SeqCst), 3);
        drop((a, c));
    }

    #[test]
    fn a_broken_connection_makes_room_for_a_new_one() {
        let made = Arc::new(AtomicUsize::new(0));
        let m = made.clone();
        let settings = Settings {
            maximum: 1,
            ..Settings::default()
        };
        let pool = Pool::new(settings, move || Ok(m.fetch_add(1, Ordering::SeqCst))).unwrap();
        let a = pool.get().unwrap();
        assert_eq!(*a, 0);
        a.discard();
        assert_eq!(pool.open(), 0);
        assert_eq!(*pool.get().unwrap(), 1);
        assert_eq!(pool.open(), 1);
    }

    #[test]
    fn failing_connections_are_retried_then_reported() {
        let tries = Arc::new(AtomicUsize::new(0));
        let t = tries.clone();
        let settings = Settings {
            initial: 0,
            attempts: 3,
            pause: Duration::from_millis(1),
            ..Settings::default()
        };
        let pool: Pool<()> = Pool::new(settings, move || {
            t.fetch_add(1, Ordering::SeqCst);
            Err("refused".into())
        })
        .unwrap();
        let e = pool.get().err().unwrap();
        assert!(e.contains("after 3 attempts"), "{e}");
        assert_eq!(tries.load(Ordering::SeqCst), 3);
        assert_eq!(pool.open(), 0);
    }
}
