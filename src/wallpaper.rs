//! Setting a saved picture as the desktop wallpaper, by asking the system's own tools.
//!
//! Windows: PowerShell calls `SystemParametersInfo`. macOS: `osascript` tells System Events.
//! Linux: KDE Plasma's `plasma-apply-wallpaperimage`, GNOME-family `gsettings` (light and dark
//! keys), Xfce's `xfconf-query` for every monitor, or `feh` as a last resort.

use std::path::Path;
use std::process::Command;

/// One command to try: program and arguments.
#[derive(Debug, PartialEq)]
pub struct Step {
    pub program: String,
    pub args: Vec<String>,
}

fn step(program: &str, args: &[&str]) -> Step {
    Step { program: program.into(), args: args.iter().map(|a| a.to_string()).collect() }
}

/// The ways to try, in order, for this system. `desktop` is `XDG_CURRENT_DESKTOP` on Linux.
/// Each group's steps all run; the first group whose first step succeeds wins.
pub fn plan(os: &str, desktop: &str, path: &Path) -> Vec<Vec<Step>> {
    let p = path.to_string_lossy().to_string();
    match os {
        "windows" => {
            let quoted = p.replace('\'', "''");
            let script = format!(
                "Add-Type -TypeDefinition 'using System.Runtime.InteropServices; public class VfWall {{ [DllImport(\"user32.dll\", CharSet = CharSet.Unicode)] public static extern int SystemParametersInfo(int a, int b, string c, int d); }}'; \
                 if ([VfWall]::SystemParametersInfo(20, 0, '{quoted}', 3) -eq 0) {{ exit 1 }}"
            );
            vec![vec![step("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script])]]
        }
        "macos" => {
            let quoted = p.replace('\\', "\\\\").replace('"', "\\\"");
            vec![vec![step("osascript", &["-e", &format!("tell application \"System Events\" to tell every desktop to set picture to \"{quoted}\"")])]]
        }
        _ => {
            let uri = format!("file://{p}");
            let kde = vec![step("plasma-apply-wallpaperimage", &[&p])];
            let gnome = vec![
                step("gsettings", &["set", "org.gnome.desktop.background", "picture-uri", &uri]),
                step("gsettings", &["set", "org.gnome.desktop.background", "picture-uri-dark", &uri]),
                step("gsettings", &["set", "org.gnome.desktop.background", "picture-options", "zoom"]),
            ];
            let cinnamon = vec![step("gsettings", &["set", "org.cinnamon.desktop.background", "picture-uri", &uri])];
            let mate = vec![step("gsettings", &["set", "org.mate.background", "picture-filename", &p])];
            // Xfce keeps a setting per monitor and workspace: set every last-image key there is.
            let xfce = vec![step(
                "sh",
                &["-c", &format!("keys=$(xfconf-query -c xfce4-desktop -l | grep last-image); [ -n \"$keys\" ] || exit 1; for k in $keys; do xfconf-query -c xfce4-desktop -p \"$k\" -s '{}'; done", p.replace('\'', "'\\''"))],
            )];
            let feh = vec![step("feh", &["--bg-fill", &p])];
            let d = desktop.to_ascii_lowercase();
            let mut order = Vec::new();
            if d.contains("kde") {
                order.push(kde);
            } else if d.contains("cinnamon") {
                order.push(cinnamon);
            } else if d.contains("mate") {
                order.push(mate);
            } else if d.contains("xfce") {
                order.push(xfce);
            } else {
                // GNOME, Unity, Budgie, Pantheon, COSMIC and unknown desktops: GNOME's keys
                // first, then the others in case the desktop is not reported.
                order.push(gnome);
                order.push(kde);
                order.push(xfce);
            }
            order.push(feh);
            order
        }
    }
}

/// Set `path` (a saved picture) as the wallpaper. On failure, says what was tried.
pub fn set(path: &Path) -> Result<(), String> {
    let path = path.canonicalize().map_err(|e| format!("{}: {e}", path.display()))?;
    // Windows' canonical form starts with \\?\, which the system setting does not accept.
    let path = std::path::PathBuf::from(path.to_string_lossy().trim_start_matches(r"\\?\").to_string());
    let os = std::env::consts::OS;
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let mut tried = Vec::new();
    for group in plan(os, &desktop, &path) {
        let mut ok = true;
        for (i, s) in group.iter().enumerate() {
            let good = Command::new(&s.program).args(&s.args).output().is_ok_and(|o| o.status.success());
            if i == 0 && !good {
                ok = false;
                break;
            }
        }
        if ok {
            return Ok(());
        }
        tried.push(group[0].program.clone());
    }
    Err(format!("the desktop did not accept it (tried {})", tried.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_desktops_pick_their_own_tool_first() {
        let p = Path::new("/home/u/Pictures/a b.png");
        assert_eq!(plan("linux", "KDE", p)[0][0].program, "plasma-apply-wallpaperimage");
        let g = plan("linux", "ubuntu:GNOME", p);
        assert_eq!(g[0][0].args, ["set", "org.gnome.desktop.background", "picture-uri", "file:///home/u/Pictures/a b.png"]);
        assert_eq!(g[0][1].args[2], "picture-uri-dark");
        assert_eq!(plan("linux", "X-Cinnamon", p)[0][0].args[1], "org.cinnamon.desktop.background");
        assert_eq!(plan("linux", "XFCE", p)[0][0].program, "sh");
        // feh is always the last resort
        assert_eq!(plan("linux", "", p).last().unwrap()[0].program, "feh");
    }

    #[test]
    fn windows_and_mac_quote_the_path() {
        let w = plan("windows", "", Path::new(r"C:\Users\o'neil\a.png"));
        assert!(w[0][0].args[3].contains(r"'C:\Users\o''neil\a.png'"));
        let m = plan("macos", "", Path::new("/Users/x/\"q\".png"));
        assert!(m[0][0].args[1].contains(r#"\"q\".png"#));
    }
}
