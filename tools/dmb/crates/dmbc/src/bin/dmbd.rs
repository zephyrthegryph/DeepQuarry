//! Compatibility launcher; the compiler executable itself certifies version identity.
//!
//! The launcher starts its sibling `dmbc` with `--serve-daemon`. Two guards keep it from launching itself (a copy where
//! the file named `dmbc` holds the launcher's bytes once spawned itself thousands of times): it refuses when the sibling
//! is the launcher's own image (the same bytes), and it marks the child's environment (`DMB_LAUNCHER_PARENT`), so a
//! launcher started by a launcher (a sibling that is another launcher build) exits with an error instead of launching.

/// Set in the environment of the process the launcher starts: the launcher's process id.
const PARENT_MARKER: &str = "DMB_LAUNCHER_PARENT";

fn main() {
    let result = (|| -> Result<std::process::ExitStatus, String> {
        if let Some(parent) = std::env::var_os(PARENT_MARKER) {
            return Err(format!(
                "started by the launcher (process {}): the sibling compiler is a launcher, not dmbc; refusing to launch again",
                parent.to_string_lossy()
            ));
        }
        let launcher = std::env::current_exe().map_err(|error| format!("current executable: {error}"))?;
        let compiler = launcher.with_file_name(if cfg!(windows) { "dmbc.exe" } else { "dmbc" });
        if same_image(&launcher, &compiler) {
            return Err(format!(
                "{} is this launcher's own image, not the compiler; refusing to launch it",
                compiler.display()
            ));
        }
        let mut command = std::process::Command::new(&compiler);
        command.arg("--serve-daemon").env(PARENT_MARKER, std::process::id().to_string());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        command.status().map_err(|error| format!("{}: {error}", compiler.display()))
    })();
    match result {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => {
            eprintln!("dmbd: {error}");
            std::process::exit(1);
        }
    }
}

/// Whether `other` holds the same bytes as the running launcher's image (a copy or the file itself). A sibling that
/// cannot be read is left to the launch, which reports it.
fn same_image(launcher: &std::path::Path, other: &std::path::Path) -> bool {
    let (Ok(a), Ok(b)) = (std::fs::metadata(launcher), std::fs::metadata(other)) else {
        return false;
    };
    if a.len() != b.len() {
        return false;
    }
    matches!((std::fs::read(launcher), std::fs::read(other)), (Ok(a), Ok(b)) if a == b)
}
