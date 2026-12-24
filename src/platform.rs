//! Small OS-specific helpers: window focus, keeping the cursor inside the game
//! window while playing, and the phone's system bars, visibility and Back.
//!
//! macroquad's own `set_cursor_grab` switches the mouse to relative
//! ("first-person") mode and stops reporting the real pointer position, which
//! is wrong for aiming at a spot on screen. So on Windows the cursor is
//! confined directly with `ClipCursor`, keeping normal pointer behaviour.
//! Elsewhere these are no-ops; keyboard and wheel aiming still work.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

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
}

/// Android: MainActivity.java reports focus, visibility and the sizes of the
/// system bars through these functions. They're called on Android's UI thread,
/// so the values are atomics that the game reads each frame.
#[cfg(target_os = "android")]
mod imp {
    use macroquad::miniquad::native::android::{attach_jni_env, ACTIVITY};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};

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
}

#[cfg(not(any(windows, target_os = "android")))]
mod imp {
    pub fn focused() -> bool {
        true
    }

    pub fn confine_cursor(_on: bool) {}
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
pub use imp::{confine_cursor, focused};
#[cfg(target_os = "android")]
pub use imp::{insets, keep_drawing, leave};
