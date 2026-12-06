use rustydream_savefile::{Savefile, SavefileLimits};
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args_os().skip(1);
    let root = PathBuf::from(arguments.next().ok_or(
        "usage: rd-savefile-import-text <project-root> <source-relative-path> <export.txt>",
    )?);
    let source = PathBuf::from(arguments.next().ok_or("missing source-relative-path")?);
    let export = PathBuf::from(arguments.next().ok_or("missing ExportText file")?);
    if arguments.next().is_some() {
        return Err("unexpected extra argument".into());
    }
    if source.is_absolute() {
        return Err("source-relative-path must be relative to the project root".into());
    }
    let source_host = root.join(&source);
    if !source_host.is_file() {
        return Err(format!("source savefile does not exist: {}", source_host.display()).into());
    }
    let sidecar = sidecar_path(&source);
    let sidecar_host = root.join(&sidecar);
    if sidecar_host.exists() {
        return Err(format!(
            "refusing to overwrite existing migration sidecar: {}",
            sidecar_host.display()
        )
        .into());
    }
    let text = std::fs::read_to_string(&export)?;
    let mut savefile = Savefile::open(&root, &sidecar, SavefileLimits::default())?;
    savefile.import_byond_export_text(&text)?;
    savefile.flush()?;
    println!("{}", sidecar_host.display());
    Ok(())
}

fn sidecar_path(source: &Path) -> PathBuf {
    let mut value = source.as_os_str().to_owned();
    value.push(".rustydream.json");
    PathBuf::from(value)
}
