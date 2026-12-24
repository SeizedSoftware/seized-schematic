//! What a printer's driver is set to on Windows (HDOC-047, PAGE-054; ADR-0285): the DEVMODE
//! structure, which the driver's own dialog fills and the driver alone understands. It is kept
//! with a job's driver options as text; only paper and orientation are read from it here.

use std::ptr::{null, null_mut};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use windows_sys::Win32::Foundation::{GetLastError, HWND};
use windows_sys::Win32::Graphics::Gdi::{
    DEVMODEW, DM_IN_BUFFER, DM_IN_PROMPT, DM_ORIENTATION, DM_OUT_BUFFER, DM_PAPERLENGTH,
    DM_PAPERSIZE, DM_PAPERWIDTH,
};
use windows_sys::Win32::Graphics::Printing::{
    ClosePrinter, DocumentPropertiesW, OpenPrinterW, PRINTER_HANDLE, PRINTER_INFO_9W, SetPrinterW,
};
use windows_sys::Win32::Storage::Xps::{DC_PAPERS, DC_PAPERSIZE, DeviceCapabilitiesW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

use super::{DriverChoices, SheetPaper, SystemDialog};

/// The driver option that holds the DEVMODE, as base64.
const KEY: &str = "DEVMODE";

const PORTRAIT: i16 = 1;
const LANDSCAPE: i16 = 2;
/// `IDOK`, what the dialog answers when it was not cancelled.
const OK: i32 = 1;
/// How far a driver's paper may be from the one asked for (mm).
const TOLERANCE: f64 = 1.5;

/// A driver's settings: a DEVMODE and what the driver keeps behind it, in words so that the
/// structure is aligned.
#[derive(Clone)]
struct Mode(Vec<u32>);

impl Mode {
    fn empty(bytes: usize) -> Mode {
        // Never shorter than the structure, whatever a driver says.
        Mode(vec![0; bytes.max(size_of::<DEVMODEW>()).div_ceil(4)])
    }

    /// The settings kept in `options`; none if there are none, or if the text is not one.
    fn kept(options: &DriverChoices) -> Option<Mode> {
        let bytes = STANDARD.decode(options.get(KEY)?).ok()?;
        let mut m = Mode::empty(bytes.len());
        for (w, b) in m.0.iter_mut().zip(bytes.chunks(4)) {
            let mut four = [0; 4];
            four[..b.len()].copy_from_slice(b);
            *w = u32::from_ne_bytes(four);
        }
        let d = m.get();
        // The driver reads as far as the structure says, which a damaged text may overstate.
        let used = usize::from(d.dmSize) + usize::from(d.dmDriverExtra);
        (d.dmSize > 0 && used <= bytes.len()).then_some(m)
    }

    fn keep(&self, options: &mut DriverChoices) {
        let bytes: Vec<u8> = self.0.iter().flat_map(|w| w.to_ne_bytes()).collect();
        options.insert(KEY.into(), STANDARD.encode(bytes));
    }

    fn get(&self) -> &DEVMODEW {
        // SAFETY: the buffer is at least as long as the structure (`empty`), aligned to 4 as
        // it asks, and every bit pattern is a value of its fields.
        unsafe { &*self.0.as_ptr().cast() }
    }

    fn get_mut(&mut self) -> &mut DEVMODEW {
        // SAFETY: as in `get`.
        unsafe { &mut *self.0.as_mut_ptr().cast() }
    }

    fn ptr(&mut self) -> *mut DEVMODEW {
        self.0.as_mut_ptr().cast()
    }
}

/// A printer's driver, open.
struct Driver {
    handle: PRINTER_HANDLE,
    name: Vec<u16>,
}

impl Drop for Driver {
    fn drop(&mut self) {
        // SAFETY: opened by `Driver::open` and closed once, here.
        unsafe { ClosePrinter(self.handle) };
    }
}

fn last_error(what: &str) -> String {
    // SAFETY: reads this thread's last error code.
    let code = unsafe { GetLastError() };
    format!(
        "{what}: {}",
        std::io::Error::from_raw_os_error(code.cast_signed())
    )
}

impl Driver {
    fn open(printer: &str) -> Result<Driver, String> {
        let name: Vec<u16> = printer.encode_utf16().chain([0]).collect();
        let mut handle = PRINTER_HANDLE::default();
        // SAFETY: the name ends with 0 and the handle is written before it is used.
        let opened = unsafe { OpenPrinterW(name.as_ptr(), &mut handle, null()) };
        match opened {
            0 => Err(last_error(printer)),
            _ => Ok(Driver { handle, name }),
        }
    }

    /// `from`, or the user's settings of this printer, as the driver corrects them; with
    /// `dialog` after its own dialog. None when that was cancelled.
    fn settle(&self, from: Option<&Mode>, dialog: Option<HWND>) -> Result<Option<Mode>, String> {
        let window = dialog.unwrap_or(null_mut());
        let name = self.name.as_ptr();
        // SAFETY: with neither buffer the call only tells how many bytes the driver needs.
        let size = unsafe { DocumentPropertiesW(window, self.handle, name, null_mut(), null(), 0) };
        let size = usize::try_from(size).map_err(|_| last_error("The printer driver"))?;
        let mut out = Mode::empty(size);
        let mut flags = DM_OUT_BUFFER;
        if from.is_some() {
            flags |= DM_IN_BUFFER;
        }
        if dialog.is_some() {
            flags |= DM_IN_PROMPT;
        }
        let input = from.map_or(null(), |m| m.0.as_ptr().cast());
        // SAFETY: `out` has the bytes the driver asked for, and `input` is null or a whole
        // DEVMODE with what follows it (`Mode::kept`, or from this function).
        let done =
            unsafe { DocumentPropertiesW(window, self.handle, name, out.ptr(), input, flags) };
        match done {
            OK => Ok(Some(out)),
            n if n < 0 => Err(last_error("The printer driver")),
            _ => Ok(None),
        }
    }

    /// The settings kept in `options`, else the user's own.
    fn start(&self, options: &DriverChoices) -> Result<Mode, String> {
        if let Some(kept) = Mode::kept(options)
            // Of another printer or an older driver: the driver says so, and starts anew.
            && let Ok(Some(m)) = self.settle(Some(&kept), None)
        {
            return Ok(m);
        }
        self.settle(None, None)?
            .ok_or_else(|| "The printer driver gives no settings".into())
    }

    /// The papers the driver knows: its number and size (tenths of a millimetre).
    fn papers(&self) -> Vec<(u16, (i32, i32))> {
        // The port is only needed by printers of Windows 3.
        let port = [0u16];
        let ask = |what, out: *mut u16| {
            // SAFETY: `out` is null, which asks for the count, or has room for that many.
            unsafe { DeviceCapabilitiesW(self.name.as_ptr(), port.as_ptr(), what, out, null()) }
        };
        let n = usize::try_from(ask(DC_PAPERS, null_mut())).unwrap_or(0);
        let mut numbers = vec![0u16; n];
        // Of each paper a POINT: its width and length.
        let mut sizes = vec![[0i32; 2]; n];
        if n == 0
            || ask(DC_PAPERS, numbers.as_mut_ptr()) < 1
            || ask(DC_PAPERSIZE, sizes.as_mut_ptr().cast()) < 1
        {
            return Vec::new();
        }
        let sizes = sizes.into_iter().map(|[w, h]| (w, h));
        numbers.into_iter().zip(sizes).collect()
    }

    /// The paper `m` prints on.
    fn paper(&self, m: &Mode) -> Option<SheetPaper> {
        let d = m.get();
        // SAFETY: a printer's DEVMODE has this side of the union, plain numbers.
        let p = unsafe { d.Anonymous1.Anonymous1 };
        let measured = [DM_PAPERWIDTH, DM_PAPERLENGTH]
            .iter()
            .all(|f| d.dmFields & f != 0);
        let size = if measured && p.dmPaperWidth > 0 && p.dmPaperLength > 0 {
            (i32::from(p.dmPaperWidth), i32::from(p.dmPaperLength))
        } else {
            let number = p.dmPaperSize.cast_unsigned();
            self.papers().into_iter().find(|(n, _)| *n == number)?.1
        };
        let (w, h) = (f64::from(size.0) / 10.0, f64::from(size.1) / 10.0);
        Some(SheetPaper {
            size: (w.min(h), w.max(h)),
            landscape: d.dmFields & DM_ORIENTATION != 0 && p.dmOrientation == LANDSCAPE,
        })
    }

    /// `m` on `paper`; none if the driver does not take it.
    fn on_paper(&self, mut m: Mode, paper: SheetPaper) -> Result<Option<Mode>, String> {
        let near = |(w, h): (i32, i32)| {
            let (w, h) = (f64::from(w) / 10.0, f64::from(h) / 10.0);
            let (w, h) = (w.min(h), w.max(h));
            (w - paper.size.0).abs() <= TOLERANCE && (h - paper.size.1).abs() <= TOLERANCE
        };
        let known = self.papers().into_iter().find(|(_, s)| near(*s));
        let tenths = |v: f64| (v * 10.0).round() as i16;
        let d = m.get_mut();
        d.dmFields |= DM_ORIENTATION;
        d.dmFields &= !(DM_PAPERSIZE | DM_PAPERWIDTH | DM_PAPERLENGTH);
        d.dmFields |= match known {
            Some(_) => DM_PAPERSIZE,
            None => DM_PAPERWIDTH | DM_PAPERLENGTH,
        };
        // SAFETY: as in `paper`.
        let p = unsafe { &mut d.Anonymous1.Anonymous1 };
        p.dmOrientation = if paper.landscape { LANDSCAPE } else { PORTRAIT };
        p.dmPaperSize = known.map_or(0, |(n, _)| n.cast_signed());
        p.dmPaperWidth = known.map_or(tenths(paper.size.0), |_| 0);
        p.dmPaperLength = known.map_or(tenths(paper.size.1), |_| 0);
        // A driver puts a paper it has in place of one it has not, so look at what it made.
        let m = self.settle(Some(&m), None)?;
        Ok(m.filter(|m| {
            self.paper(m)
                .is_some_and(|got| near(((got.size.0 * 10.0) as i32, (got.size.1 * 10.0) as i32)))
        }))
    }

    /// Makes `m` what the user's programs print with on this printer.
    fn make_default(&self, m: &mut Mode) -> Result<(), String> {
        let info = PRINTER_INFO_9W { pDevMode: m.ptr() };
        // SAFETY: level 9 takes this structure, whose DEVMODE lives through the call.
        match unsafe { SetPrinterW(self.handle, 9, (&raw const info).cast(), 0) } {
            0 => Err(last_error("The printer driver")),
            _ => Ok(()),
        }
    }
}

/// The driver's own dialog for `printer`, set to `options` and `paper` when it opens.
pub fn dialog(
    printer: &str,
    options: &DriverChoices,
    paper: Option<SheetPaper>,
) -> Result<SystemDialog, String> {
    let driver = Driver::open(printer)?;
    let mut m = driver.start(options)?;
    if let Some(p) = paper
        && let Some(set) = driver.on_paper(m.clone(), p)?
    {
        m = set;
    }
    // SAFETY: only asks which window of this thread is active, which the dialog then blocks.
    let window = unsafe { GetActiveWindow() };
    let Some(chosen) = driver.settle(Some(&m), Some(window))? else {
        return Ok(SystemDialog::Cancelled);
    };
    let mut options = options.clone();
    chosen.keep(&mut options);
    Ok(SystemDialog::Chosen {
        options,
        paper: driver.paper(&chosen),
    })
}

/// `options` with `printer`'s driver set to `paper`; none if it has no such paper.
pub fn with_paper(
    printer: &str,
    options: &DriverChoices,
    paper: SheetPaper,
) -> Result<Option<DriverChoices>, String> {
    let driver = Driver::open(printer)?;
    let m = driver.on_paper(driver.start(options)?, paper)?;
    Ok(m.map(|m| {
        let mut options = options.clone();
        m.keep(&mut options);
        options
    }))
}

/// Runs `print` with `printer` set to `options`: the program that prints a file for us takes
/// its settings from the user's own of that printer, which come back afterwards.
pub fn printing_with<T>(
    printer: &str,
    options: &DriverChoices,
    print: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let Some(kept) = Mode::kept(options) else {
        return print();
    };
    let driver = Driver::open(printer)?;
    let mut own = driver.start(&DriverChoices::new())?;
    let Some(mut wanted) = driver.settle(Some(&kept), None)? else {
        return Err("The printer driver does not take its own settings".into());
    };
    driver.make_default(&mut wanted)?;
    let printed = print();
    let restored = driver.make_default(&mut own);
    let printed = printed?;
    restored.map(|()| printed)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;
    use crate::spool::{Spooler, SystemSpooler};

    #[test]
    fn a_driver_is_set_to_a_paper_and_gives_the_user_s_settings_back() {
        // HDOC-047, with the printer Windows itself brings.
        let name = "Microsoft Print to PDF";
        if !SystemSpooler.printers().iter().any(|p| p.name == name) {
            // Past the harness, which keeps what a passing test prints to itself.
            let _ = writeln!(std::io::stderr(), "not tested: there is no {name}");
            return;
        }
        let paper = |options: &DriverChoices| {
            let d = Driver::open(name).unwrap();
            let m = d.start(options).unwrap();
            d.paper(&m).unwrap()
        };
        let none = DriverChoices::new();
        let before = paper(&none);
        for (size, landscape) in [((297.0, 420.0), true), ((210.0, 297.0), false)] {
            let want = SheetPaper { size, landscape };
            let set = with_paper(name, &none, want).unwrap().unwrap();
            let got = paper(&set);
            assert_eq!(got.landscape, landscape);
            assert!((got.size.0 - size.0).abs() < 1.5 && (got.size.1 - size.1).abs() < 1.5);
            // While it prints, the user's settings are those.
            let during = printing_with(name, &set, || Ok(paper(&none))).unwrap();
            assert_eq!(during, got);
            assert_eq!(paper(&none), before);
        }
        // What is no DEVMODE is not given to the driver.
        for text in ["", "AAAA", "not base64"] {
            let odd = DriverChoices::from([(KEY.to_string(), text.to_string())]);
            assert_eq!(paper(&odd), before);
        }
    }
}
