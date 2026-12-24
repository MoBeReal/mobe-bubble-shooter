//! Small OS-specific helpers: window focus and keeping the cursor inside the
//! game window while playing.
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

#[cfg(not(windows))]
mod imp {
    pub fn focused() -> bool {
        true
    }

    pub fn confine_cursor(_on: bool) {}
}

pub use imp::{confine_cursor, focused};
