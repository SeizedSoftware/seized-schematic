//! 3D mice: devices with a knob that is pushed and turned in six directions, and buttons
//! (HLIB-047, ADR-0314). They are read through the socket of the open driver spacenavd,
//! which runs on Linux, BSD and macOS; Windows has no open driver.
//!
//! The view the mouse pointer is over follows the knob, or the last one it was over: the knob
//! is worked with the other hand, while the pointer may be on a command. The buttons are
//! shortcuts like the keys (`shortcut::button`).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use eframe::egui;

use crate::listener::Wake;

/// Where the driver listens unless [`SOCKET_VARIABLE`] names another place.
const SOCKET: &str = "/var/run/spnav.sock";
/// The variable the driver's own library reads the place from.
const SOCKET_VARIABLE: &str = "SPNAV_SOCKET";
/// How often a driver that does not run is looked for: it may be started, or the device's
/// owner may restart it, while the program is open.
const RETRY: Duration = Duration::from_secs(5);

/// What the driver reports for a knob held at its end. The driver scales it by the user's
/// sensitivity, so this only sets what a sensitivity of 1 feels like.
const FULL: f64 = 350.0;
/// The speeds at [`FULL`], for each second: heights of the view, the exponent of e, radians.
const PAN: f64 = 1.0;
const ZOOM: f64 = 1.5;
const TURN: f64 = 2.0;
/// The longest time one report stands for: the first one after a rest names the whole rest.
const LONGEST_MS: i32 = 50;

/// What a device did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    Moved(Motion),
    /// Button `n` as the driver counts them, from 0.
    Pressed(u32),
}

/// How the knob moved the scene: the user holds the object, not the camera.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Motion {
    /// To the right and up, in heights of the view.
    pub pan: [f64; 2],
    /// The natural logarithm of the magnification.
    pub zoom: f64,
    /// About the axes to the right, up and towards the user, in radians.
    pub turn: [f64; 3],
}

impl Motion {
    fn add(&mut self, m: Motion) {
        self.pan = [self.pan[0] + m.pan[0], self.pan[1] + m.pan[1]];
        self.zoom += m.zoom;
        for (a, b) in self.turn.iter_mut().zip(m.turn) {
            *a += b;
        }
    }

    pub fn turns(&self) -> bool {
        self.turn != [0.0; 3]
    }
}

/// The size of a report: eight numbers of 32 bits in the computer's byte order.
const REPORT: usize = 32;

/// Reads a report of the driver's first protocol, which it speaks to every program that asks
/// for no other: the kind, the push along x, y, z, the turn about them, and the time in
/// milliseconds; or the kind and a button. Its z axis points away from the user.
fn decode(report: &[u8; REPORT]) -> Option<Event> {
    let mut n = [0i32; REPORT / 4];
    for (n, b) in n.iter_mut().zip(report.as_chunks().0) {
        *n = i32::from_ne_bytes(*b);
    }
    match n[0] {
        0 => {
            let seconds = f64::from(n[7].clamp(0, LONGEST_MS)) / 1000.0;
            let part = |k: usize, speed: f64| f64::from(n[k]) / FULL * speed * seconds;
            Some(Event::Moved(Motion {
                pan: [part(1, PAN), part(2, PAN)],
                zoom: -part(3, ZOOM),
                turn: [part(4, TURN), part(5, TURN), -part(6, TURN)],
            }))
        }
        1 => u32::try_from(n[1]).ok().map(Event::Pressed),
        // A button let go, and reports of later protocols.
        _ => None,
    }
}

/// The connection to the driver, and what the devices did since the last frame.
#[derive(Default)]
pub struct Mouse3d {
    events: Option<Receiver<Event>>,
    /// The buttons pressed for this frame.
    pub buttons: Vec<u32>,
}

impl Mouse3d {
    /// Listens to the driver where it is expected, on a system it runs on.
    pub fn listen(&mut self, wake: Wake) {
        if !cfg!(unix) {
            return;
        }
        let place = std::env::var_os(SOCKET_VARIABLE).map_or_else(|| SOCKET.into(), PathBuf::from);
        self.listen_at(place, wake);
    }

    fn listen_at(&mut self, place: PathBuf, wake: Wake) {
        let (send, events) = channel();
        self.events = Some(events);
        let reader = std::thread::Builder::new().name("3D mouse".into());
        // Without the thread there is no 3D mouse, and nothing else is the worse for it.
        let _ = reader.spawn(move || {
            while read(&place, &send, &wake) {
                std::thread::sleep(RETRY);
            }
        });
    }

    /// Hands what the devices did to the views and to [`Mouse3d::buttons`]. Every program
    /// hears the driver, so what comes while another one is worked in is not for this one.
    pub fn poll(&mut self, ctx: &egui::Context) {
        self.buttons.clear();
        let mut motion: Option<Motion> = None;
        for e in self.events.iter().flat_map(Receiver::try_iter) {
            match e {
                Event::Moved(m) => motion.get_or_insert_default().add(m),
                Event::Pressed(n) => self.buttons.push(n),
            }
        }
        let away = ctx.input(|i| {
            let mut windows = i.raw.viewports.values().peekable();
            windows.peek().is_some() && windows.all(|v| v.focused == Some(false))
        });
        if away {
            self.buttons.clear();
            motion = None;
        }
        ctx.data_mut(|d| {
            let p: &mut Pending = d.get_temp_mut_or_default(egui::Id::NULL);
            // The view that was to follow is no longer shown.
            if p.motion.is_some() {
                p.view = None;
            }
            p.motion = motion;
        });
    }

    #[cfg(test)]
    pub fn from_events(events: Receiver<Event>) -> Mouse3d {
        Mouse3d {
            events: Some(events),
            ..Default::default()
        }
    }
}

#[cfg(unix)]
fn connect(place: &Path) -> std::io::Result<impl Read> {
    std::os::unix::net::UnixStream::connect(place)
}

#[cfg(not(unix))]
fn connect(_: &Path) -> std::io::Result<impl Read> {
    Err::<std::io::Empty, _>(std::io::ErrorKind::Unsupported.into())
}

/// Reads reports until the driver ends or the program no longer listens; whether to look for
/// the driver again.
fn read(place: &Path, send: &Sender<Event>, wake: &Wake) -> bool {
    let Ok(mut driver) = connect(place) else {
        return true;
    };
    let mut report = [0; REPORT];
    while driver.read_exact(&mut report).is_ok() {
        if let Some(e) = decode(&report) {
            if send.send(e).is_err() {
                return false;
            }
            wake.wake();
        }
    }
    true
}

/// The motion of this frame and the view that follows the knob.
#[derive(Debug, Clone, Default)]
struct Pending {
    motion: Option<Motion>,
    view: Option<egui::Id>,
}

/// Whether the knob moved and no view took it yet.
pub fn waiting(ctx: &egui::Context) -> bool {
    ctx.data(|d| {
        d.get_temp::<Pending>(egui::Id::NULL)
            .is_some_and(|p| p.motion.is_some())
    })
}

/// The motion for the view drawn as `view`, when it is the one that follows.
pub fn take(view: &egui::Response) -> Option<Motion> {
    view.ctx.data_mut(|d| {
        let p: &mut Pending = d.get_temp_mut_or_default(egui::Id::NULL);
        if view.hovered() {
            p.view = Some(view.id);
        }
        if p.view.is_some_and(|v| v != view.id) {
            return None;
        }
        let motion = p.motion.take()?;
        p.view = Some(view.id);
        Some(motion)
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The report of a knob pushed and turned for 20 ms.
    fn report(kind: i32, values: [i32; 6]) -> [u8; REPORT] {
        let mut out = [0; REPORT];
        let all = [&[kind][..], &values, &[20]].concat();
        for (to, n) in out.as_chunks_mut().0.iter_mut().zip(all) {
            *to = n.to_ne_bytes();
        }
        out
    }

    #[test]
    fn reports_are_read_with_the_object_in_the_hand() {
        let Some(Event::Moved(m)) = decode(&report(0, [350, 0, 350, 0, 0, 175])) else {
            panic!("no motion")
        };
        // To the right, away from the user, and turned about the axis away from them.
        assert!((m.pan[0] - 0.02).abs() < 1e-9 && m.pan[1] == 0.0, "{m:?}");
        assert!((m.zoom + 0.03).abs() < 1e-9, "{m:?}");
        assert!((m.turn[2] + 0.02).abs() < 1e-9, "{m:?}");
        assert_eq!(
            decode(&report(1, [3, 1, 0, 0, 0, 0])),
            Some(Event::Pressed(3))
        );
        assert_eq!(decode(&report(2, [3, 0, 0, 0, 0, 0])), None);
        // A rest before the first report is no motion.
        let mut late = report(0, [350, 0, 0, 0, 0, 0]);
        late[28..].copy_from_slice(&60_000i32.to_ne_bytes());
        let Some(Event::Moved(m)) = decode(&late) else {
            panic!("no motion")
        };
        assert!((m.pan[0] - 0.05).abs() < 1e-9, "{m:?}");
    }

    #[cfg(unix)]
    #[test]
    fn the_driver_is_read_from_its_socket() {
        use std::io::Write as _;
        let tmp = tempfile::tempdir().unwrap();
        let place = tmp.path().join("spnav.sock");
        let driver = std::os::unix::net::UnixListener::bind(&place).unwrap();
        let mut mouse = Mouse3d::default();
        mouse.listen_at(place, Wake::default());
        let (mut stream, _) = driver.accept().unwrap();
        // In two pieces, as a socket may deliver it.
        let r = report(1, [7, 1, 0, 0, 0, 0]);
        stream.write_all(&r[..10]).unwrap();
        stream.write_all(&r[10..]).unwrap();
        let events = mouse.events.as_ref().unwrap();
        let got = events.recv_timeout(Duration::from_secs(20)).unwrap();
        assert_eq!(got, Event::Pressed(7));
    }
}
