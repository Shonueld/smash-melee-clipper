//! Starts the rendering Dolphin so the player never sees it.
//!
//! On Windows Dolphin is started with its first window hidden (SW_HIDE), and any
//! window it opens later is hidden the moment it appears.

use std::ffi::OsString;
use std::fs::File;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideMode {
    /// Normal desktop, windows hidden as soon as they appear.
    HideWindows,
    /// Leave the window alone.
    Visible,
}

impl HideMode {
    pub fn parse(s: &str) -> Self {
        match s {
            "visible" => Self::Visible,
            _ => Self::HideWindows,
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    use std::process::{Child, Command, Stdio};

    pub struct Proc(Child);

    pub fn spawn(program: &Path, args: &[OsString], _mode: HideMode) -> anyhow::Result<(Proc, File)> {
        let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let out = child.stdout.take().unwrap();
        use std::os::fd::{FromRawFd, IntoRawFd};
        let file = unsafe { File::from_raw_fd(out.into_raw_fd()) };
        Ok((Proc(child), file))
    }

    impl Proc {
        pub fn exited(&mut self) -> bool {
            matches!(self.0.try_wait(), Ok(Some(_)))
        }
        pub fn set_idle(&mut self, _idle: bool) {}
        pub fn kill(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use windows_sys::Win32::Foundation::{CloseHandle, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, HWND, LPARAM, WAIT_TIMEOUT};
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::System::Pipes::CreatePipe;
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, SetPriorityClass, TerminateProcess, WaitForSingleObject, BELOW_NORMAL_PRIORITY_CLASS, CREATE_NEW_PROCESS_GROUP,
        IDLE_PRIORITY_CLASS, PROCESS_INFORMATION, STARTF_USESHOWWINDOW, STARTF_USESTDHANDLES, STARTUPINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, ShowWindow, SW_HIDE};

    pub struct Proc {
        process: HANDLE,
        stop_hider: Arc<AtomicBool>,
    }

    unsafe impl Send for Proc {}

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// Quotes one argument the way the MSVC runtime parses command lines.
    fn quote(arg: &std::ffi::OsStr, out: &mut Vec<u16>) {
        let s: Vec<u16> = arg.encode_wide().collect();
        let needs = s.is_empty() || s.iter().any(|&c| c == b' ' as u16 || c == b'\t' as u16 || c == b'"' as u16);
        if !needs {
            out.extend_from_slice(&s);
            return;
        }
        out.push(b'"' as u16);
        let mut backslashes = 0;
        for &c in &s {
            if c == b'\\' as u16 {
                backslashes += 1;
            } else {
                if c == b'"' as u16 {
                    out.extend(std::iter::repeat(b'\\' as u16).take(backslashes * 2 + 1));
                } else {
                    out.extend(std::iter::repeat(b'\\' as u16).take(backslashes));
                }
                backslashes = 0;
                out.push(c);
            }
        }
        out.extend(std::iter::repeat(b'\\' as u16).take(backslashes * 2));
        out.push(b'"' as u16);
    }

    struct HideCtx {
        pid: u32,
    }

    unsafe extern "system" fn hide_cb(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        let ctx = &*(lparam as *const HideCtx);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == ctx.pid && IsWindowVisible(hwnd) != 0 {
            ShowWindow(hwnd, SW_HIDE);
        }
        1
    }

    pub fn spawn(program: &Path, args: &[OsString], mode: HideMode) -> anyhow::Result<(Proc, File)> {
        unsafe {
            let mut sa: SECURITY_ATTRIBUTES = std::mem::zeroed();
            sa.nLength = std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32;
            sa.bInheritHandle = 1;
            let mut read: HANDLE = std::ptr::null_mut();
            let mut write: HANDLE = std::ptr::null_mut();
            if CreatePipe(&mut read, &mut write, &sa, 0) == 0 {
                anyhow::bail!("CreatePipe failed: {}", std::io::Error::last_os_error());
            }
            SetHandleInformation(read, HANDLE_FLAG_INHERIT, 0);

            let mut si: STARTUPINFOW = std::mem::zeroed();
            si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            si.dwFlags = STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW;
            // SW_HIDE: Dolphin's first ShowWindow uses this, so its window never appears.
            si.wShowWindow = if mode == HideMode::Visible { 1 } else { 0 };
            si.hStdOutput = write;
            si.hStdError = write;
            si.hStdInput = std::ptr::null_mut();

            let mut cmd: Vec<u16> = Vec::new();
            quote(program.as_os_str(), &mut cmd);
            for a in args {
                cmd.push(b' ' as u16);
                quote(a, &mut cmd);
            }
            cmd.push(0);
            let cwd = program.parent().map(|p| wide(p.as_os_str()));

            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
            let ok = CreateProcessW(
                std::ptr::null(),
                cmd.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
                CREATE_NEW_PROCESS_GROUP | BELOW_NORMAL_PRIORITY_CLASS,
                std::ptr::null(),
                cwd.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
                &si,
                &mut pi,
            );
            CloseHandle(write);
            if ok == 0 {
                let e = std::io::Error::last_os_error();
                CloseHandle(read);
                anyhow::bail!("Couldn't start Dolphin: {e}");
            }
            CloseHandle(pi.hThread);

            // On the visible desktop, hide Dolphin's windows as soon as they show up.
            let stop_hider = Arc::new(AtomicBool::new(false));
            if mode == HideMode::HideWindows {
                let stop = stop_hider.clone();
                let pid = pi.dwProcessId;
                std::thread::spawn(move || {
                    let ctx = HideCtx { pid };
                    while !stop.load(Ordering::SeqCst) {
                        EnumWindows(Some(hide_cb), &ctx as *const HideCtx as LPARAM);
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                });
            }

            let file = File::from_raw_handle(read as _);
            Ok((Proc { process: pi.hProcess, stop_hider }, file))
        }
    }

    impl Proc {
        pub fn exited(&mut self) -> bool {
            unsafe { WaitForSingleObject(self.process, 0) != WAIT_TIMEOUT }
        }
        /// Idle priority while the player is in a game, so the render only uses spare CPU.
        pub fn set_idle(&mut self, idle: bool) {
            unsafe {
                SetPriorityClass(self.process, if idle { IDLE_PRIORITY_CLASS } else { BELOW_NORMAL_PRIORITY_CLASS });
            }
        }
        pub fn kill(&mut self) {
            unsafe {
                TerminateProcess(self.process, 1);
                WaitForSingleObject(self.process, 5000);
            }
        }
    }

    impl Drop for Proc {
        fn drop(&mut self) {
            self.stop_hider.store(true, Ordering::SeqCst);
            unsafe {
                CloseHandle(self.process);
            }
        }
    }
}

pub use imp::spawn;
