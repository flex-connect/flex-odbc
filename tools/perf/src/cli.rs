//! Command-line parsing for the benchmark.

use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::PathBuf;

use crate::mock::server::ServeOptions;

/// Which target the run benchmarks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Local,
    Mock,
    Sidecar,
}

/// The transport a mock or sidecar run drives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportChoice {
    Library,
    Dll(PathBuf),
    /// The in-process Driver Manager (`odbc32.dll`), selected by `--dm`.
    Dm,
}

impl TransportChoice {
    /// The report's `transport` value.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Library => "library",
            Self::Dll(_) => "dll",
            Self::Dm => "dm",
        }
    }
}

/// The resolved run options.
#[derive(Debug, Clone)]
pub struct Options {
    pub iterations: usize,
    pub warmup: usize,
    pub out: Option<PathBuf>,
    pub compare: Option<PathBuf>,
    pub enforce: bool,
    /// Fail with exit 4 when the baseline's machine tag does not match.
    pub require_match: bool,
    pub target: Target,
    pub transport: Option<TransportChoice>,
    /// The DSN name `--dm` passes to the Driver Manager as `DSN=<dsn>;`.
    pub dsn: Option<String>,
    /// The bare sidecar command line `--target sidecar` spawns and extends
    /// with the TLS flags.
    pub sidecar_command: Option<String>,
    pub scan_rows: usize,
    pub environments: usize,
    /// Omit the two LOB phases, which stream 120 MB each regardless of
    /// `--iterations` and `--scan-rows`.
    pub skip_lob: bool,
}

/// A successfully parsed command line.
#[derive(Debug, Clone)]
pub enum Parsed {
    Help,
    Run(Options),
    /// The hidden perf-sidecar mode.
    Serve(ServeOptions),
}

pub(crate) const DEFAULT_ITERATIONS: usize = 30;
pub(crate) const DEFAULT_WARMUP: usize = 5;
pub(crate) const DEFAULT_SCAN_ROWS: usize = 1_000_000;
pub(crate) const DEFAULT_ENVIRONMENTS: usize = 4;

/// Whether a flag consumes the next argument as its value.
///
/// `parse_args`, `parse_serve`, and warm-up argument stripping share this
/// predicate so they cannot disagree about which values belong to flags.
pub(crate) fn flag_takes_value(flag: &str) -> bool {
    matches!(
        flag,
        "--target"
            | "--sidecar"
            | "--dll"
            | "--dsn"
            | "--iterations"
            | "--warmup"
            | "--scan-rows"
            | "--environments"
            | "--out"
            | "--compare"
            | "--tls-cert"
            | "--tls-key"
            | "--bind"
            | "--token-file"
    )
}

/// Parse the process arguments. The first element is the program name.
#[allow(clippy::too_many_lines)]
// Every flag is parsed in one pass so duplicate and conflict errors stay in
// argument order.
pub fn parse_args<I>(args: I) -> Result<Parsed, String>
where
    I: IntoIterator<Item = OsString>,
{
    let mut args: Vec<OsString> = args.into_iter().collect();
    if !args.is_empty() {
        args.remove(0);
    }

    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(Parsed::Help);
    }
    if args.iter().any(|arg| arg == "--serve") {
        return parse_serve(&args);
    }

    let mut local = false;
    let mut target: Option<String> = None;
    let mut library = false;
    let mut dll: Option<PathBuf> = None;
    let mut dm = false;
    let mut dsn: Option<String> = None;
    let mut sidecar_command: Option<String> = None;
    let mut iterations: Option<usize> = None;
    let mut warmup: Option<usize> = None;
    let mut scan_rows: Option<usize> = None;
    let mut environments: Option<usize> = None;
    let mut out: Option<PathBuf> = None;
    let mut compare: Option<PathBuf> = None;
    let mut enforce = false;
    let mut require_match = false;
    let mut skip_lob = false;

    let mut index = 0;
    while index < args.len() {
        let flag = args[index].to_string_lossy().into_owned();
        match flag.as_str() {
            "--local" => {
                if local {
                    return Err("--local may appear only once".to_owned());
                }
                local = true;
            }
            "--target" => {
                if target.is_some() {
                    return Err("--target may appear only once".to_owned());
                }
                let value = next_value(&args, &mut index, "--target")?;
                let text = value
                    .to_str()
                    .ok_or_else(|| "--target requires a target name".to_owned())?;
                if text != "mock" && text != "sidecar" {
                    return Err(format!(
                        "--target accepts \"mock\" or \"sidecar\", got {text:?}"
                    ));
                }
                target = Some(text.to_owned());
            }
            "--sidecar" => {
                if sidecar_command.is_some() {
                    return Err("--sidecar may appear only once".to_owned());
                }
                let value = next_value(&args, &mut index, "--sidecar")?;
                let text = value
                    .to_str()
                    .ok_or_else(|| "--sidecar requires a command line".to_owned())?;
                if text.trim().is_empty() {
                    return Err("--sidecar requires a non-empty command line".to_owned());
                }
                sidecar_command = Some(text.to_owned());
            }
            "--library" => {
                if library {
                    return Err("--library may appear only once".to_owned());
                }
                library = true;
            }
            "--dll" => {
                if dll.is_some() {
                    return Err("--dll may appear only once".to_owned());
                }
                let value = next_value(&args, &mut index, "--dll")?;
                dll = Some(PathBuf::from(value));
            }
            "--dm" => {
                if dm {
                    return Err("--dm may appear only once".to_owned());
                }
                dm = true;
            }
            "--dsn" => {
                if dsn.is_some() {
                    return Err("--dsn may appear only once".to_owned());
                }
                let value = next_value(&args, &mut index, "--dsn")?;
                let text = value
                    .to_str()
                    .ok_or_else(|| "--dsn requires a name".to_owned())?;
                if text.trim().is_empty() {
                    return Err("--dsn requires a non-empty name".to_owned());
                }
                dsn = Some(text.to_owned());
            }
            "--iterations" => {
                if iterations.is_some() {
                    return Err("--iterations may appear only once".to_owned());
                }
                let value = next_value(&args, &mut index, "--iterations")?;
                iterations = Some(parse_count("--iterations", &value, 1)?);
            }
            "--warmup" => {
                if warmup.is_some() {
                    return Err("--warmup may appear only once".to_owned());
                }
                let value = next_value(&args, &mut index, "--warmup")?;
                warmup = Some(parse_count("--warmup", &value, 0)?);
            }
            "--scan-rows" => {
                if scan_rows.is_some() {
                    return Err("--scan-rows may appear only once".to_owned());
                }
                let value = next_value(&args, &mut index, "--scan-rows")?;
                scan_rows = Some(parse_count("--scan-rows", &value, 1)?);
            }
            "--environments" => {
                if environments.is_some() {
                    return Err("--environments may appear only once".to_owned());
                }
                let value = next_value(&args, &mut index, "--environments")?;
                environments = Some(parse_count("--environments", &value, 1)?);
            }
            "--out" => {
                if out.is_some() {
                    return Err("--out may appear only once".to_owned());
                }
                let value = next_value(&args, &mut index, "--out")?;
                out = Some(PathBuf::from(value));
            }
            "--compare" => {
                if compare.is_some() {
                    return Err("--compare may appear only once".to_owned());
                }
                let value = next_value(&args, &mut index, "--compare")?;
                compare = Some(PathBuf::from(value));
            }
            "--enforce" => {
                if enforce {
                    return Err("--enforce may appear only once".to_owned());
                }
                enforce = true;
            }
            "--require-match" => {
                if require_match {
                    return Err("--require-match may appear only once".to_owned());
                }
                require_match = true;
            }
            "--skip-lob" => {
                if skip_lob {
                    return Err("--skip-lob may appear only once".to_owned());
                }
                skip_lob = true;
            }
            _ => return Err(format!("unknown argument {flag:?}")),
        }
        index += 1;
    }

    if local {
        if target.is_some() {
            return Err("--target is not valid with --local".to_owned());
        }
        if library {
            return Err("--library is not valid with --local".to_owned());
        }
        if dll.is_some() {
            return Err("--dll is not valid with --local".to_owned());
        }
        if dm {
            return Err("--dm is not valid with --local".to_owned());
        }
        if dsn.is_some() {
            return Err("--dsn is not valid with --local".to_owned());
        }
        if sidecar_command.is_some() {
            return Err("--sidecar is not valid with --local".to_owned());
        }
        if scan_rows.is_some() {
            return Err("--scan-rows is valid only with --target mock".to_owned());
        }
        if environments.is_some() {
            return Err(
                "--environments is valid only with --target mock or --target sidecar".to_owned(),
            );
        }
        if skip_lob {
            return Err("--skip-lob is valid only with --target mock".to_owned());
        }
        if enforce && compare.is_none() {
            return Err("--enforce requires --compare".to_owned());
        }
        if require_match && compare.is_none() {
            return Err("--require-match requires --compare".to_owned());
        }
        return Ok(Parsed::Run(Options {
            iterations: iterations.unwrap_or(DEFAULT_ITERATIONS),
            warmup: warmup.unwrap_or(DEFAULT_WARMUP),
            out,
            compare,
            enforce,
            require_match,
            target: Target::Local,
            transport: None,
            dsn: None,
            sidecar_command: None,
            scan_rows: DEFAULT_SCAN_ROWS,
            environments: DEFAULT_ENVIRONMENTS,
            skip_lob: false,
        }));
    }

    let Some(target_name) = target.as_deref() else {
        return Err("--local or --target mock or --target sidecar is required".to_owned());
    };
    if dsn.is_some() && !dm {
        return Err("--dsn requires --dm".to_owned());
    }
    if dm && dsn.is_none() {
        return Err("--dm requires --dsn".to_owned());
    }
    match target_name {
        "mock" => {
            if sidecar_command.is_some() {
                return Err("--sidecar is not valid with --target mock".to_owned());
            }
        }
        "sidecar" => {
            if sidecar_command.is_none() {
                return Err("--target sidecar requires --sidecar".to_owned());
            }
            if scan_rows.is_some() {
                return Err("--scan-rows is valid only with --target mock".to_owned());
            }
            if skip_lob {
                return Err("--skip-lob is valid only with --target mock".to_owned());
            }
        }
        other => {
            return Err(format!(
                "--target accepts \"mock\" or \"sidecar\", got {other:?}"
            ));
        }
    }
    let transport = match (library, dll, dm) {
        (true, None, false) => TransportChoice::Library,
        (false, Some(path), false) => TransportChoice::Dll(path),
        (false, None, true) => TransportChoice::Dm,
        (false, None, false) => {
            return Err(format!(
                "--target {target_name} requires exactly one of --library, --dll, or --dm"
            ));
        }
        _ => {
            return Err(format!(
                "--target {target_name} accepts only one of --library, --dll, or --dm"
            ));
        }
    };
    if enforce && compare.is_none() {
        return Err("--enforce requires --compare".to_owned());
    }
    if require_match && compare.is_none() {
        return Err("--require-match requires --compare".to_owned());
    }
    let target = match target_name {
        "sidecar" => Target::Sidecar,
        _ => Target::Mock,
    };

    Ok(Parsed::Run(Options {
        iterations: iterations.unwrap_or(DEFAULT_ITERATIONS),
        warmup: warmup.unwrap_or(DEFAULT_WARMUP),
        out,
        compare,
        enforce,
        require_match,
        target,
        transport: Some(transport),
        dsn,
        sidecar_command,
        scan_rows: scan_rows.unwrap_or(DEFAULT_SCAN_ROWS),
        environments: environments.unwrap_or(DEFAULT_ENVIRONMENTS),
        skip_lob,
    }))
}

fn parse_serve(args: &[OsString]) -> Result<Parsed, String> {
    let mut serve = false;
    let mut tls_cert: Option<PathBuf> = None;
    let mut tls_key: Option<PathBuf> = None;
    let mut bind: Option<SocketAddr> = None;
    let mut token_file: Option<PathBuf> = None;

    let mut index = 0;
    while index < args.len() {
        let flag = args[index].to_string_lossy().into_owned();
        match flag.as_str() {
            "--serve" => {
                if serve {
                    return Err("--serve may appear only once".to_owned());
                }
                serve = true;
            }
            "--tls-cert" => {
                if tls_cert.is_some() {
                    return Err("--tls-cert may appear only once".to_owned());
                }
                tls_cert = Some(PathBuf::from(next_value(args, &mut index, "--tls-cert")?));
            }
            "--tls-key" => {
                if tls_key.is_some() {
                    return Err("--tls-key may appear only once".to_owned());
                }
                tls_key = Some(PathBuf::from(next_value(args, &mut index, "--tls-key")?));
            }
            "--bind" => {
                if bind.is_some() {
                    return Err("--bind may appear only once".to_owned());
                }
                let value = next_value(args, &mut index, "--bind")?;
                let text = value
                    .to_str()
                    .ok_or_else(|| "--bind requires an address".to_owned())?;
                bind = Some(
                    text.parse()
                        .map_err(|_| format!("--bind expects ADDR, got {text:?}"))?,
                );
            }
            "--token-file" => {
                if token_file.is_some() {
                    return Err("--token-file may appear only once".to_owned());
                }
                token_file = Some(PathBuf::from(next_value(args, &mut index, "--token-file")?));
            }
            _ => return Err(format!("unknown argument {flag:?}")),
        }
        index += 1;
    }

    Ok(Parsed::Serve(ServeOptions {
        tls_cert: tls_cert.ok_or_else(|| "--serve requires --tls-cert".to_owned())?,
        tls_key: tls_key.ok_or_else(|| "--serve requires --tls-key".to_owned())?,
        bind: bind.ok_or_else(|| "--serve requires --bind".to_owned())?,
        token_file: token_file.ok_or_else(|| "--serve requires --token-file".to_owned())?,
    }))
}

fn next_value(args: &[OsString], index: &mut usize, flag: &str) -> Result<OsString, String> {
    if !flag_takes_value(flag) {
        return Err(format!("{flag} does not take a value"));
    }
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn parse_count(flag: &str, value: &OsString, minimum: usize) -> Result<usize, String> {
    let text = value
        .to_str()
        .ok_or_else(|| format!("{flag} requires an integer value"))?;
    let parsed: i64 = text
        .parse()
        .map_err(|_| format!("{flag} expects an integer, got {text:?}"))?;
    if parsed < minimum as i64 {
        return Err(format!("{flag} must be at least {minimum}, got {parsed}"));
    }
    usize::try_from(parsed).map_err(|_| format!("{flag} value {parsed} is out of range"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_value_rejects_flag_without_value() {
        let args = vec![OsString::from("--local")];
        let mut index = 0;
        let error = next_value(&args, &mut index, "--local").expect_err("a usage error");
        assert_eq!(error, "--local does not take a value");
        assert_eq!(index, 0);
    }
}
