//! Lets a new build replace the program while an older copy of it is still running.
//!
//! On Windows a running program's file can't be deleted or overwritten, so Cargo fails with
//! "Access is denied" when it tries to put the new vista-forge.exe in place. A running
//! program's file *can* be renamed, though: this script moves the old one aside (to
//! vista-forge.old-<n>.exe) before the new one is linked, and tidies up old copies that are
//! no longer running. The running window keeps working from the renamed file.
//!
//! It also puts the program's icon (assets/icon/vista-forge.ico) into the Windows executable,
//! so Explorer, the taskbar and shortcuts show it. (No rerun-if-changed is printed: the
//! renaming above has to happen before every link.)

fn main() {
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let Some(out) = std::env::var_os("OUT_DIR") else { return };
    // OUT_DIR is <target>/<profile>/build/<package>-<hash>/out
    let Some(profile_dir) = std::path::Path::new(&out).ancestors().nth(3) else { return };
    let exe = profile_dir.join("vista-forge.exe");

    // the icon, as a resource of the executable; a missing resource compiler only costs the
    // icon, not the build
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon/vista-forge.ico");
    if let Err(e) = res.compile_for("vista-forge") {
        println!("cargo::warning=the program icon was not embedded: {e}");
    }

    // remove old copies that are no longer in use (deleting a running one just fails)
    if let Ok(entries) = std::fs::read_dir(profile_dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("vista-forge.old-") && name.ends_with(".exe") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    if exe.exists() {
        for n in 0..1000 {
            let aside = profile_dir.join(format!("vista-forge.old-{n}.exe"));
            if aside.exists() {
                continue;
            }
            let _ = std::fs::rename(&exe, &aside);
            break;
        }
    }
}
