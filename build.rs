//! Embeds the application icon and version details into the Windows .exe,
//! so it shows in File Explorer, on shortcuts and in the taskbar.
//! On other platforms this does nothing.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/bubble_shooter.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon/bubble_shooter.ico")
        .set("ProductName", "MoBe Bubble Shooter")
        .set("FileDescription", "MoBe Bubble Shooter");
    // A missing resource compiler shouldn't stop the game from building.
    if let Err(e) = res.compile() {
        println!("cargo:warning=could not embed the .exe icon: {e}");
    }
}
