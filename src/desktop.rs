//! AppKit owns the main thread. Server requests may request activation from any thread.
#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{c_char, c_int, CString};

    unsafe extern "C" {
        fn vibe_desktop_run(launch_url: *const c_char) -> c_int;
        fn vibe_desktop_show();
    }

    pub fn run(url: &str) -> Result<(), String> {
        let url = CString::new(url).map_err(|_| "작업 공간 주소를 읽을 수 없습니다.")?;
        // The bridge copies the address before entering AppKit's main run loop.
        match unsafe { vibe_desktop_run(url.as_ptr()) } {
            0 => Ok(()),
            _ => Err("macOS 작업 공간을 시작할 수 없습니다.".into()),
        }
    }

    pub fn show() {
        // The bridge schedules the window operation on AppKit's main thread.
        unsafe { vibe_desktop_show() };
    }
}

#[cfg(target_os = "macos")]
pub use macos::{run, show};

#[cfg(not(target_os = "macos"))]
pub fn run(_url: &str) -> Result<(), String> {
    Err("데스크톱 상태 메뉴는 macOS에서 지원합니다.".into())
}

#[cfg(not(target_os = "macos"))]
pub fn show() {}
