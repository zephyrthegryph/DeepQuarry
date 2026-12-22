//! Parse the established CLI and capture the caller's cache namespace without file IO.
use crate::request::{BuildCommand, BuildRequest, Command};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn parse(arguments: &[String]) -> Result<Command, Box<dyn std::error::Error>> {
    if arguments.iter().any(|arg| arg == "--verify") {
        return Ok(Command::Verify(arguments.to_vec()));
    }
    let mut args = arguments.iter().cloned();
    let command = args.next().unwrap_or_else(|| "--help".into());
    if command == "gc" {
        return Ok(Command::Gc {
            project: args
                .next()
                .unwrap_or_else(|| "fluffstation.dme".into())
                .into(),
        });
    }
    if command == "stats" {
        return Ok(Command::Stats {
            project: args
                .next()
                .unwrap_or_else(|| "fluffstation.dme".into())
                .into(),
        });
    }
    if command == "explain" {
        let target = args
            .next()
            .ok_or("explain requires an absolute procedure path")?;
        return Ok(Command::Explain {
            target,
            project: args
                .next()
                .unwrap_or_else(|| "fluffstation.dme".into())
                .into(),
        });
    }
    if command == "--help" || command == "-h" {
        return Ok(Command::Help);
    }
    let command = match command.as_str() {
        "compile" => BuildCommand::Compile,
        _ => return Err("expected compile".into()),
    };
    let mut project = None;
    let mut defines = BTreeMap::new();
    let mut workers = 2usize;
    let mut engine_template = None;
    let mut bootstrap_catalog = false;
    let mut progress_enabled = false;
    let mut output_store = None;
    let mut exact_inputs = false;
    let mut no_cache = false;
    let mut record_inputs = None;
    let mut replay_inputs = None;
    let mut live_base = None;
    let mut artifact_directory = None;
    let mut no_daemon = false;
    let mut trace_path = None;
    let mut warnings = crate::diagnostics::WarningPolicy::default();
    let mut emit_image = None;
    let mut native_bundle = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--emit-image" | "--native-bundle" => {
                if emit_image.is_some() { return Err("select only one image output".into()); }
                native_bundle = arg == "--native-bundle";
                let path = args.next().ok_or("--emit-image requires a file")?;
                emit_image = Some(std::path::absolute(path)?);
            }
            "--warnings-as-errors" => warnings.as_errors = true,
            "--ignore-warning" => {
                let codes = args.next().ok_or("--ignore-warning requires a warning code")?;
                warnings.ignored.extend(
                    codes.split(',').map(str::trim).filter(|code| !code.is_empty()).map(str::to_owned),
                );
            }
            "--no-daemon" => no_daemon = true,
            "--exact-inputs" => exact_inputs = true,
            "--no-cache" => no_cache = true,
            "--trace" => {
                let path = PathBuf::from(args.next().ok_or("--trace requires a file")?);
                trace_path.get_or_insert(path);
            }
            "--record-inputs" => {
                record_inputs = Some(PathBuf::from(
                    args.next().ok_or("--record-inputs requires a directory")?,
                ))
            }
            "--replay-inputs" => {
                replay_inputs = Some(PathBuf::from(
                    args.next().ok_or("--replay-inputs requires a directory")?,
                ))
            }
            "--live-base" => live_base = Some(args.next().ok_or("--live-base requires image:archive:bytes:nonce")?),
            "--artifact-directory" => {
                artifact_directory = Some(PathBuf::from(
                    args.next()
                        .ok_or("--artifact-directory requires a directory")?,
                ))
            }
            "--bootstrap-catalog" => bootstrap_catalog = true,
            "--progress" => progress_enabled = true,
            "--output-store" => {
                if output_store
                    .replace(PathBuf::from(
                        args.next().ok_or("--output-store requires a path")?,
                    ))
                    .is_some()
                {
                    return Err("--output-store accepts one directory".into());
                }
            }
            "--engine-template" => {
                if engine_template
                    .replace(PathBuf::from(
                        args.next().ok_or("--engine-template requires a path")?,
                    ))
                    .is_some()
                {
                    return Err("--engine-template accepts one template".into());
                }
            }
            "--workers" => {
                workers = args.next().ok_or("--workers requires a number")?.parse()?;
                if workers == 0 {
                    return Err("--workers must be positive".into());
                }
            }
            "-D" => {
                define(&mut defines, &args.next().ok_or("-D requires a name")?)?;
            }
            _ if arg.starts_with("-D") => define(&mut defines, &arg[2..])?,
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}").into()),
            _ => {
                if project.replace(PathBuf::from(arg)).is_some() {
                    return Err("compile accepts one project manifest".into());
                }
            }
        }
    }
    Ok(Command::Build(Box::new(BuildRequest {
        command,
        project: project.ok_or("a project manifest is required")?,
        defines,
        workers,
        engine_template,
        bootstrap_catalog,
        progress_enabled,
        output_store,
        exact_inputs,
        no_cache,
        cache_root: Some(crate::request::client_cache_root()?),
        record_inputs,
        replay_inputs,
        live_base,
        artifact_directory,
        no_daemon,
        trace_path,
        warnings,
        emit_image,
        native_bundle,
    })))
}

fn define(
    defines: &mut BTreeMap<String, String>,
    input: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let (name, value) = input.split_once('=').unwrap_or((input, "1"));
    if name.is_empty()
        || !name.chars().enumerate().all(|(index, ch)| {
            ch == '_' || ch.is_ascii_alphabetic() || (index != 0 && ch.is_ascii_digit())
        })
    {
        return Err(format!("invalid define name {name:?}").into());
    }
    defines.insert(name.into(), value.into());
    Ok(())
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
