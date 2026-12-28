//! Small OS-specific helpers: window focus, keeping the cursor inside the game
//! window while playing, the phone's system bars, visibility and Back, and the
//! system's side of updating the game (see update.rs).
//!
//! macroquad's own `set_cursor_grab` switches the mouse to relative
//! ("first-person") mode and stops reporting the real pointer position, which
//! is wrong for aiming at a spot on screen. So on Windows the cursor is
//! confined directly with `ClipCursor`, keeping normal pointer behaviour.
//! Elsewhere these are no-ops; keyboard and wheel aiming still work.

/// What came of starting an update.
#[allow(dead_code)] // no system uses all of them
pub enum Outcome {
    /// The new version is starting, so this one should close.
    Close,
    /// The system has taken over.
    Wait,
    Failed,
}

/// Larger downloads than this are given up.
#[cfg(any(windows, target_os = "android"))]
const MAX_DOWNLOAD: usize = 200 << 20;

#[cfg(windows)]
mod imp {
    use super::{Outcome, MAX_DOWNLOAD};
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};
    use std::ptr::null;
    use std::sync::OnceLock;

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetActiveWindow() -> *mut c_void;
        fn GetClientRect(hwnd: *mut c_void, rect: *mut Rect) -> i32;
        fn ClientToScreen(hwnd: *mut c_void, point: *mut Point) -> i32;
        fn ClipCursor(rect: *const Rect) -> i32;
    }

    /// Non-null only while one of this program's windows is the active window.
    pub fn focused() -> bool {
        unsafe { !GetActiveWindow().is_null() }
    }

    /// Confines the cursor to the game window's client area, or frees it.
    /// Called every frame while locked, so moving or resizing the window
    /// keeps the confinement in the right place.
    pub fn confine_cursor(on: bool) {
        unsafe {
            let hwnd = GetActiveWindow();
            if !on || hwnd.is_null() {
                ClipCursor(std::ptr::null());
                return;
            }
            let mut rc = Rect::default();
            if GetClientRect(hwnd, &mut rc) == 0 {
                return;
            }
            let mut top_left = Point { x: rc.left, y: rc.top };
            let mut bottom_right = Point { x: rc.right, y: rc.bottom };
            ClientToScreen(hwnd, &mut top_left);
            ClientToScreen(hwnd, &mut bottom_right);
            let clip = Rect {
                left: top_left.x,
                top: top_left.y,
                right: bottom_right.x,
                bottom: bottom_right.y,
            };
            ClipCursor(&clip);
        }
    }

    // WinINet, the Windows component for simple downloads. It follows
    // redirects, checks certificates and uses the system's proxy settings.
    #[link(name = "wininet")]
    extern "system" {
        fn InternetOpenW(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> *mut c_void;
        fn InternetOpenUrlW(net: *mut c_void, url: *const u16, headers: *const u16, len: u32, flags: u32, context: usize) -> *mut c_void;
        fn InternetReadFile(file: *mut c_void, buffer: *mut u8, len: u32, read: *mut u32) -> i32;
        fn InternetCloseHandle(handle: *mut c_void) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(hwnd: *mut c_void, verb: *const u16, file: *const u16, args: *const u16, dir: *const u16, show: i32) -> isize;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub fn in_background(job: fn()) {
        std::thread::spawn(job);
    }

    /// Fetches a whole file. An error page counts as one too, so check the result.
    pub fn download(url: &str) -> Option<Vec<u8>> {
        /// Closes its handle whichever way the download ends.
        struct Handle(*mut c_void);
        impl Drop for Handle {
            fn drop(&mut self) {
                if !self.0.is_null() {
                    unsafe { InternetCloseHandle(self.0) };
                }
            }
        }
        // INTERNET_FLAG_RELOAD, _NO_CACHE_WRITE, _NO_COOKIES and _NO_UI.
        const FLAGS: u32 = 0x8000_0000 | 0x0400_0000 | 0x0008_0000 | 0x0000_0200;
        unsafe {
            let net = Handle(InternetOpenW(wide("MoBeBubbleShooter").as_ptr(), 0, null(), null(), 0));
            if net.0.is_null() {
                return None;
            }
            let file = Handle(InternetOpenUrlW(net.0, wide(url).as_ptr(), null(), 0, FLAGS, 0));
            if file.0.is_null() {
                return None;
            }
            let mut all = Vec::new();
            let mut part = vec![0u8; 64 * 1024];
            loop {
                let mut read = 0;
                if InternetReadFile(file.0, part.as_mut_ptr(), part.len() as u32, &mut read) == 0 {
                    return None;
                }
                if read == 0 {
                    return Some(all);
                }
                all.extend_from_slice(&part[..read as usize]);
                if all.len() > MAX_DOWNLOAD {
                    return None;
                }
            }
        }
    }

    /// Where the game was started from. Asked only once, before an update
    /// renames the file.
    fn exe() -> Option<&'static PathBuf> {
        static EXE: OnceLock<Option<PathBuf>> = OnceLock::new();
        EXE.get_or_init(|| std::env::current_exe().ok()).as_ref()
    }

    /// The version this one replaced goes away once it has closed.
    pub fn tidy_up() {
        if let Some(exe) = exe() {
            let old = exe.with_extension("old");
            if old.exists() {
                std::thread::spawn(move || {
                    for _ in 0..20 {
                        if std::fs::remove_file(&old).is_ok() {
                            return;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(500));
                    }
                });
            }
        }
    }

    /// Updates go straight into place, so there's never one waiting.
    pub fn kept_update() -> Option<Vec<u8>> {
        None
    }

    pub fn keep_update(new: &[u8]) -> bool {
        exe().is_some_and(|exe| swap(exe, new))
    }

    /// Puts a new program in place of a running one, under the same name so
    /// that shortcuts still work. Windows lets a running program be renamed,
    /// though not overwritten or deleted.
    pub(super) fn swap(exe: &Path, new: &[u8]) -> bool {
        let (fresh, old) = (exe.with_extension("new"), exe.with_extension("old"));
        let written = std::fs::write(&fresh, new).is_ok();
        if written && std::fs::rename(exe, &old).is_ok() {
            if std::fs::rename(&fresh, exe).is_ok() {
                return true;
            }
            let _ = std::fs::rename(&old, exe);
        }
        let _ = std::fs::remove_file(&fresh);
        false
    }

    /// The new version is already in place: start it.
    pub fn start_update() -> Outcome {
        match exe().map(|exe| std::process::Command::new(exe).spawn()) {
            Some(Ok(_)) => Outcome::Close,
            _ => Outcome::Failed,
        }
    }

    pub fn open_page(url: &str) {
        unsafe { ShellExecuteW(std::ptr::null_mut(), null(), wide(url).as_ptr(), null(), null(), 1) };
    }
}

/// Android: MainActivity.java reports focus, visibility and the sizes of the
/// system bars through these functions. They're called on Android's UI thread,
/// so the values are atomics that the game reads each frame.
#[cfg(target_os = "android")]
mod imp {
    use super::{Outcome, MAX_DOWNLOAD};
    use macroquad::miniquad::native::android::{attach_jni_env, ndk_sys, ndk_utils, ACTIVITY};
    use std::ffi::{c_void, CString};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
    use std::sync::Mutex;

    static VISIBLE: AtomicBool = AtomicBool::new(true);
    static FOCUSED: AtomicBool = AtomicBool::new(true);
    /// Set on losing focus and cleared when read, so the game pauses even if
    /// it drew no frame while it was away.
    static LOST_FOCUS: AtomicBool = AtomicBool::new(false);
    static INSET_TOP: AtomicI32 = AtomicI32::new(0);
    static INSET_BOTTOM: AtomicI32 = AtomicI32::new(0);

    #[no_mangle]
    extern "C" fn Java_io_github_mobereal_bubbleshooter_MainActivity_nativeFocus(_: *mut c_void, _: *mut c_void, on: u8) {
        FOCUSED.store(on != 0, Relaxed);
        if on == 0 {
            LOST_FOCUS.store(true, Relaxed);
        } else {
            // Back from Android's questions about installing. It doesn't say
            // when the player leaves those without an answer.
            crate::update::install_stopped(true);
        }
    }

    #[no_mangle]
    extern "C" fn Java_io_github_mobereal_bubbleshooter_MainActivity_nativeVisible(_: *mut c_void, _: *mut c_void, on: u8) {
        VISIBLE.store(on != 0, Relaxed);
        if on == 0 {
            LOST_FOCUS.store(true, Relaxed);
        }
    }

    #[no_mangle]
    extern "C" fn Java_io_github_mobereal_bubbleshooter_MainActivity_nativeInsets(_: *mut c_void, _: *mut c_void, top: i32, bottom: i32) {
        INSET_TOP.store(top, Relaxed);
        INSET_BOTTOM.store(bottom, Relaxed);
    }

    pub fn focused() -> bool {
        !LOST_FOCUS.swap(false, Relaxed) && FOCUSED.load(Relaxed)
    }

    pub fn confine_cursor(_on: bool) {}

    pub fn insets() -> (f32, f32) {
        (INSET_TOP.load(Relaxed) as f32, INSET_BOTTOM.load(Relaxed) as f32)
    }

    /// Asks for another frame, but only while the app is on screen. In the
    /// background the game thread then sleeps instead of draining the battery.
    pub fn keep_drawing() {
        if VISIBLE.load(Relaxed) {
            macroquad::miniquad::window::schedule_update();
        }
    }

    /// Goes to the home screen, like Back does in other apps.
    pub fn leave() {
        unsafe {
            let env = attach_jni_env();
            macroquad::miniquad::call_void_method!(env, ACTIVITY, "leave", "()V");
        }
    }

    static JOB: Mutex<Option<fn()>> = Mutex::new(None);

    /// Runs `job` on a thread that Java starts, because one that Rust starts
    /// couldn't end safely after calling Java.
    pub fn in_background(job: fn()) {
        *JOB.lock().unwrap() = Some(job);
        unsafe {
            let env = attach_jni_env();
            ndk_utils::call_void_method!(env, ACTIVITY, "startWork", "()V");
        }
    }

    #[no_mangle]
    extern "C" fn Java_io_github_mobereal_bubbleshooter_MainActivity_nativeWork(_: *mut c_void, _: *mut c_void) {
        let job = JOB.lock().unwrap().take();
        if let Some(job) = job {
            job();
        }
    }

    /// Calls a method of MainActivity that takes one string.
    unsafe fn call_with_text(env: *mut ndk_sys::JNIEnv, method: &str, text: &str) {
        let Ok(text) = CString::new(text) else { return };
        let text = (**env).NewStringUTF.unwrap()(env, text.as_ptr());
        let method = CString::new(method).unwrap();
        let class = (**env).GetObjectClass.unwrap()(env, ACTIVITY);
        let id = (**env).GetMethodID.unwrap()(env, class, method.as_ptr(), c"(Ljava/lang/String;)V".as_ptr());
        (**env).CallVoidMethod.unwrap()(env, ACTIVITY, id, text);
        (**env).DeleteLocalRef.unwrap()(env, class);
        (**env).DeleteLocalRef.unwrap()(env, text);
    }

    /// Fetches a whole file. Only for jobs started by `in_background`.
    pub fn download(url: &str) -> Option<Vec<u8>> {
        let url = CString::new(url).ok()?;
        unsafe {
            let env = attach_jni_env();
            let url = (**env).NewStringUTF.unwrap()(env, url.as_ptr());
            let signature = "(Ljava/lang/String;I)[B";
            let bytes = ndk_utils::call_object_method!(env, ACTIVITY, "download", signature, url, MAX_DOWNLOAD as i32);
            if bytes.is_null() {
                return None;
            }
            let len = (**env).GetArrayLength.unwrap()(env, bytes);
            let mut all = vec![0u8; len as usize];
            (**env).GetByteArrayRegion.unwrap()(env, bytes, 0, len, all.as_mut_ptr().cast());
            Some(all)
        }
    }

    pub fn tidy_up() {}

    /// The downloaded app waits in the cache, which Android may empty.
    /// (MainActivity.java points the temporary folder there.)
    fn update_path() -> PathBuf {
        std::env::temp_dir().join("update.apk")
    }

    pub fn kept_update() -> Option<Vec<u8>> {
        std::fs::read(update_path()).ok()
    }

    pub fn keep_update(new: &[u8]) -> bool {
        std::fs::write(update_path(), new).is_ok()
    }

    pub fn start_update() -> Outcome {
        unsafe { call_with_text(attach_jni_env(), "install", &update_path().to_string_lossy()) };
        Outcome::Wait
    }

    pub fn open_page(url: &str) {
        unsafe { call_with_text(attach_jni_env(), "openPage", url) };
    }

    #[no_mangle]
    extern "C" fn Java_io_github_mobereal_bubbleshooter_MainActivity_nativeInstallStopped(_: *mut c_void, _: *mut c_void, cancelled: u8) {
        crate::update::install_stopped(cancelled != 0);
    }
}

#[cfg(not(any(windows, target_os = "android")))]
mod imp {
    pub fn focused() -> bool {
        true
    }

    pub fn confine_cursor(_on: bool) {}

    // There are no releases for these systems to update to.
    pub fn in_background(_job: fn()) {}

    pub fn download(_url: &str) -> Option<Vec<u8>> {
        None
    }

    pub fn tidy_up() {}

    pub fn kept_update() -> Option<Vec<u8>> {
        None
    }

    pub fn keep_update(_new: &[u8]) -> bool {
        false
    }

    pub fn start_update() -> super::Outcome {
        super::Outcome::Failed
    }

    pub fn open_page(_url: &str) {}
}

#[cfg(not(target_os = "android"))]
mod desktop {
    /// Status and navigation bar heights in pixels. On a computer these only
    /// matter for the MOBE_PHONE preview, which pretends to be a phone.
    pub fn insets() -> (f32, f32) {
        let h = macroquad::prelude::screen_height();
        (h * 0.036, h * 0.02)
    }

    pub fn keep_drawing() {}

    pub fn leave() {
        std::process::exit(0);
    }
}

#[cfg(not(target_os = "android"))]
pub use desktop::{insets, keep_drawing, leave};
pub use imp::{confine_cursor, download, focused, in_background, keep_update, kept_update, open_page, start_update, tidy_up};
#[cfg(target_os = "android")]
pub use imp::{insets, keep_drawing, leave};

#[cfg(all(test, windows))]
mod tests {
    use super::imp::swap;

    #[test]
    fn a_running_program_can_be_swapped() {
        // A copy of a small Windows program that keeps running for a while.
        let folder = std::env::temp_dir().join(format!("mobe-swap-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let exe = folder.join("game-v1.exe");
        std::fs::copy(std::env::var("ComSpec").unwrap(), &exe).unwrap();
        let mut running = std::process::Command::new(&exe).stdin(std::process::Stdio::piped()).spawn().unwrap();
        // Windows can keep the file to itself for a moment while the program starts.
        let started = std::time::Instant::now();
        while !swap(&exe, b"version 2") {
            assert!(started.elapsed().as_secs() < 5, "a running program can't be swapped");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(std::fs::read(&exe).unwrap(), b"version 2");
        assert!(folder.join("game-v1.old").exists() && !folder.join("game-v1.new").exists());
        assert!(running.try_wait().unwrap().is_none(), "still running");
        running.kill().unwrap();
        running.wait().unwrap();
        // The next update replaces what's left of the last one.
        assert!(swap(&exe, b"version 3"));
        assert_eq!(std::fs::read(&exe).unwrap(), b"version 3");
        assert!(!swap(&folder.join("missing.exe"), b"x"));
        assert!(!folder.join("missing.new").exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
