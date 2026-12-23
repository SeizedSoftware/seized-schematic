//! Whether the program is shown on another computer than it runs on (SYS-010, docs/remote-sessions.md):
//! Remote Desktop, a published application, an X session over SSH. Taking a seat along
//! (SYS-025) is not offered there, and a crash report names it because drawing differs.

/// Whether this session is a remote one, as far as the system tells. Programs that mirror
/// the local screen (VNC, screen sharing on macOS) cannot be told from sitting in front of it.
#[cfg(windows)]
pub fn active() -> bool {
    use windows_sys::Win32::System::RemoteDesktop::{
        WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSClientProtocolType, WTSFreeMemory,
        WTSQuerySessionInformationW,
    };
    let mut buffer: *mut u16 = std::ptr::null_mut();
    let mut bytes = 0u32;
    // SAFETY: both out pointers are valid for the call. On success the system hands over a
    // buffer of `bytes` bytes, for this class one u16, which is read once and then freed.
    unsafe {
        let ok = WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSClientProtocolType,
            &mut buffer,
            &mut bytes,
        );
        if ok == 0 || buffer.is_null() {
            return false;
        }
        // 0 is the console; 1 Citrix, 2 Remote Desktop.
        let protocol = if bytes >= 2 { *buffer } else { 0 };
        WTSFreeMemory(buffer.cast());
        protocol != 0
    }
}

/// See the Windows version: here the session's environment tells.
#[cfg(not(windows))]
pub fn active() -> bool {
    in_environment(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
}

/// The variables remote sessions set: SSH, xrdp, NX, X2Go and Chrome Remote
/// Desktop.
#[cfg(not(windows))]
fn in_environment(set: impl Fn(&str) -> bool) -> bool {
    [
        "SSH_CONNECTION",
        "XRDP_SESSION",
        "NXSESSIONID",
        "X2GO_SESSION",
        "CHROME_REMOTE_DESKTOP_SESSION",
    ]
    .into_iter()
    .any(set)
}

#[cfg(test)]
mod tests {
    #[cfg(not(windows))]
    #[test]
    fn remote_sessions_are_told_by_their_variables() {
        assert!(super::in_environment(|n| n == "XRDP_SESSION"));
        assert!(super::in_environment(|n| n == "SSH_CONNECTION"));
        assert!(!super::in_environment(|n| n == "DISPLAY"));
    }

    /// The hosted runners run as a service, without a remote client.
    #[cfg(windows)]
    #[test]
    fn asking_the_system_works() {
        let _ = super::active();
    }
}
