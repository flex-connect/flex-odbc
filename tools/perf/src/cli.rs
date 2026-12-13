//! Command-line parsing for the benchmark.

use std::ffi::OsString;
use std::path::PathBuf;

/// The resolved run options.
#[derive(Debug, Clone)]
pub struct Options {
    pub iterations: usize,
    pub warmup: usize,
    pub out: Option<PathBuf>,
    pub compare: Option<PathBuf>,
    pub enforce: bool,
}

/// A successfully parsed command line.
#[derive(Debug, Clone)]
pub enum Parsed {
    Help,
    Run(Options),
}

const DEFAULT_ITERATIONS: usize = 30;
const DEFAULT_WARMUP: usize = 5;

/// Parse the process arguments. The first element is the program name.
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

    let mut local = false;
    let mut iterations: Option<usize> = None;
    let mut warmup: Option<usize> = None;
    let mut out: Option<PathBuf> = None;
    let mut compare: Option<PathBuf> = None;
    let mut enforce = false;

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
            "--target" | "--dm" | "--library" | "--dll" => {
                return Err(format!("{flag} is not implemented in this task"));
            }
            _ => return Err(format!("unknown argument {flag:?}")),
        }
        index += 1;
    }

    if !local {
        return Err("--local is required".to_owned());
    }
    if enforce && compare.is_none() {
        return Err("--enforce requires --compare".to_owned());
    }

    Ok(Parsed::Run(Options {
        iterations: iterations.unwrap_or(DEFAULT_ITERATIONS),
        warmup: warmup.unwrap_or(DEFAULT_WARMUP),
        out,
        compare,
        enforce,
    }))
}

fn next_value(args: &[OsString], index: &mut usize, flag: &str) -> Result<OsString, String> {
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
