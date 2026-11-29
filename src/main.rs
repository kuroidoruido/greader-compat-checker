//! greader-compat-checker CLI.
//!
//! Usage: greader-compat-checker --base-url <url> --user <u> --password <p>
//!   [--prefix <path>] [--fixture-port <p>] [--fixture-host <host>]
//!   [--refresh-timeout <s>] [--filter <rule-id>...] [--quick]
//!   [--tolerant|--strict] [--report-dir <dir>] [--format json,html,console]
//!   [--label <name>] [-h|--help] [-v|--version]
//!
//! Exit codes: 0 = all base rules pass, 1 = at least one fail/error,
//! 2 = server unreachable, 3 = setup impossible via GReader.

use greader_compat_checker::run;
use std::path::PathBuf;
use std::process::exit;

#[derive(Debug)]
struct Args {
    base_url: Option<String>,
    user: Option<String>,
    password: Option<String>,
    prefix: String,
    fixture_port: u16,
    fixture_host: Option<String>,
    refresh_timeout: u64,
    filter: Vec<String>,
    quick: bool,
    strict: bool,
    report_dir: Option<String>,
    formats: Vec<String>,
    label: Option<String>,
}

/// What the CLI should do after parsing.
#[derive(Debug)]
enum Cli {
    Run(Box<Args>),
    Help,
    Version,
}

fn parse_args() -> Result<Cli, String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    parse_cli(&argv)
}

/// Parse CLI args into a `Cli` action. `-h`/`--help` and `-v`/`--version` short-circuit
/// (they work even without the otherwise-required --base-url/--user/--password).
fn parse_cli(input: &[String]) -> Result<Cli, String> {
    for a in input {
        match a.as_str() {
            "-h" | "--help" => return Ok(Cli::Help),
            "-v" | "--version" => return Ok(Cli::Version),
            _ => {}
        }
    }
    parse_args_from(input).map(|a| Cli::Run(Box::new(a)))
}

/// Parse CLI args (already split into items). `--opt=value` is normalized to `--opt value`
/// (split on the FIRST '=' only, so values may contain '=').
fn parse_args_from(input: &[String]) -> Result<Args, String> {
    let mut a = Args {
        base_url: None,
        user: None,
        password: None,
        prefix: String::new(),
        fixture_port: 0,
        fixture_host: None,
        refresh_timeout: 900,
        filter: Vec::new(),
        quick: false,
        strict: false,
        report_dir: None,
        formats: vec!["json".into(), "html".into(), "console".into()],
        label: None,
    };
    // normalize --opt=value into --opt value
    let mut argv: Vec<String> = Vec::new();
    for arg0 in input {
        if let Some(eq) = arg0.find('=')
            && arg0.starts_with("--")
        {
            argv.push(arg0[..eq].to_string());
            argv.push(arg0[eq + 1..].to_string());
            continue;
        }
        argv.push(arg0.clone());
    }
    let mut i = 0;
    while i < argv.len() {
        let arg = argv[i].as_str();
        let take = |i: &mut usize| -> Result<String, String> {
            *i += 1;
            argv.get(*i)
                .cloned()
                .ok_or_else(|| format!("missing value for {arg}"))
        };
        match arg {
            "--base-url" => a.base_url = Some(take(&mut i)?),
            "--user" => a.user = Some(take(&mut i)?),
            "--password" => a.password = Some(take(&mut i)?),
            "--prefix" => a.prefix = take(&mut i)?,
            "--fixture-port" => {
                a.fixture_port = take(&mut i)?.parse().map_err(|_| "bad --fixture-port")?
            }
            "--fixture-host" => a.fixture_host = Some(take(&mut i)?),
            "--refresh-timeout" => {
                a.refresh_timeout = take(&mut i)?.parse().map_err(|_| "bad --refresh-timeout")?
            }
            "--filter" => {
                for f in take(&mut i)?.split(',') {
                    if !f.trim().is_empty() {
                        a.filter.push(f.trim().to_string());
                    }
                }
            }
            "--quick" => a.quick = true,
            "--tolerant" => a.strict = false,
            "--strict" => a.strict = true,
            "--report-dir" => a.report_dir = Some(take(&mut i)?),
            "--format" => {
                a.formats = take(&mut i)?
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            }
            "--label" => a.label = Some(take(&mut i)?),
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }
    if a.base_url.is_none() || a.user.is_none() || a.password.is_none() {
        return Err("required: --base-url, --user, --password\n\n".to_string() + &help());
    }
    Ok(a)
}

fn version() -> String {
    format!("greader-compat-checker {}", env!("CARGO_PKG_VERSION"))
}

fn help() -> String {
    format!(
        "greader-compat-checker {ver}\n\
         \n\
         Autonomous black-box conformance checker for the Google Reader (GReader) API.\n\
         \n\
         Usage:\n\
         \x20 greader-compat-checker --base-url <url> --user <u> --password <p> [options]\n\
         \n\
         Options:\n\
         \x20 --prefix <path>           GReader path prefix (auto-detected by probing if omitted)\n\
         \x20 --fixture-port <p>        fixture server port (default 0 = random free port)\n\
         \x20 --fixture-host <host>     address the TARGET uses to reach fixtures (default host.docker.internal)\n\
         \x20 --refresh-timeout <s>     max wait for the target to fetch fixture items (default 900)\n\
         \x20 --filter <id[,id...]>     run only these rule ids or category prefixes (e.g. --filter AUTH-01,SUBS-04 or --filter AUTH)\n\
         \x20 --quick                   skip rules needing a second feed refresh\n\
         \x20 --tolerant | --strict     strict turns warnings into failures (default tolerant)\n\
         \x20 --report-dir <dir>        where reports are written (default ./greader-report-<ts>)\n\
         \x20 --format json,html,console  output formats (default all three)\n\
         \x20 --label <name>            label shown in the report\n\
         \x20 -h, --help                show this help and exit\n\
         \x20 -v, --version             show version and exit\n\
         \n\
         Exit codes: 0 = all base rules pass (warnings/skips don't count), 1 = at least one\n\
         \x20 fail/error, 2 = server unreachable, 3 = setup impossible via GReader.\n\
         \n\
         Example:\n\
         \x20 greader-compat-checker --base-url http://127.0.0.1:8080 --user admin \\\n\
         \x20   --password s3cret --filter AUTH",
        ver = env!("CARGO_PKG_VERSION")
    )
}

fn main() {
    let args = match parse_args() {
        Ok(Cli::Run(a)) => *a,
        Ok(Cli::Help) => {
            println!("{}", help());
            exit(0);
        }
        Ok(Cli::Version) => {
            println!("{}", version());
            exit(0);
        }
        Err(e) => {
            eprintln!("{e}");
            exit(2);
        }
    };
    let base_url = args.base_url.unwrap();
    let user = args.user.unwrap();
    let password = args.password.unwrap();
    let label = args.label.clone().unwrap_or_else(|| base_url.clone());
    let report_dir = PathBuf::from(args.report_dir.clone().unwrap_or_else(|| {
        format!(
            "./greader-report-{}",
            greader_compat_checker::runner::now_iso().replace([':', '-'], "_")
        )
    }));
    std::fs::create_dir_all(&report_dir).expect("create report dir");

    // prefix auto-detection when omitted: probe plausible GReader paths.
    let prefix = if args.prefix.is_empty() {
        detect_prefix(&base_url, &user, &password)
    } else {
        args.prefix.clone()
    };
    println!("[checker] base-url={base_url} prefix='{prefix}'");

    let cfg = greader_compat_checker::Config {
        base_url,
        user,
        password,
        prefix,
        fixture_port: args.fixture_port,
        fixture_host: args.fixture_host,
        refresh_timeout: args.refresh_timeout,
        filter: args.filter,
        quick: args.quick,
        strict: args.strict,
        report_dir: report_dir.clone(),
        formats: args.formats.clone(),
        label,
    };
    match run(cfg) {
        Ok((report, code)) => {
            if args.formats.iter().any(|f| f == "json") {
                let _ = report.write_json(&report_dir);
            }
            if args.formats.iter().any(|f| f == "html") {
                let _ = report.write_html(&report_dir);
            }
            if args.formats.iter().any(|f| f == "console") {
                println!("{}", report.render_console(&report_dir));
            }
            exit(code);
        }
        Err(e) => {
            eprintln!("[checker] fatal: {e}");
            exit(2);
        }
    }
}

/// Generic prefix probing (no tool names): try plausible GReader paths and keep
/// the first one where /accounts/ClientLogin answers HTTP (any status).
fn detect_prefix(base_url: &str, user: &str, password: &str) -> String {
    let candidates = [
        "",
        "/api/greader.php",
        "/greader",
        "/api/greader",
        "/reader",
    ];
    let client = greader_compat_checker::Client::new(base_url, "", user, password);
    for c in candidates {
        let url = format!("{}{c}/accounts/ClientLogin", base_url.trim_end_matches('/'));
        if let Ok(r) = client.post_form_raw(&url, &[("Email", user), ("Passwd", password)])
            && r.status != 404
            && r.status != 000
        {
            println!("[checker] auto-detected prefix: '{c}'");
            return c.to_string();
        }
    }
    eprintln!("[checker] prefix auto-detection failed, using root");
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Result<Args, String> {
        parse_args_from(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    fn base() -> Vec<&'static str> {
        vec!["--base-url", "http://x", "--user", "u", "--password", "p"]
    }

    #[test]
    fn required_args_enforced() {
        assert!(args(&["--base-url", "http://x", "--user", "u"]).is_err());
        assert!(args(&[]).is_err());
        let a = args(&base()).unwrap();
        assert_eq!(a.base_url.as_deref(), Some("http://x"));
        assert_eq!(a.refresh_timeout, 900);
        assert!(!a.quick && !a.strict);
        assert!(a.filter.is_empty());
        assert_eq!(a.formats, ["json", "html", "console"]);
    }

    #[test]
    fn opt_equals_form_and_value_containing_equals() {
        let mut v = base();
        v.push("--label=a=b");
        let a = args(&v).unwrap();
        assert_eq!(a.label.as_deref(), Some("a=b"));
        let a = args(&["--base-url=http://y", "--user=u", "--password=p"]).unwrap();
        assert_eq!(a.base_url.as_deref(), Some("http://y"));
    }

    #[test]
    fn filter_splits_on_comma_and_trims() {
        let mut v = base();
        v.push("--filter");
        v.push("AUTH-01, STREAM-02 ,,");
        let a = args(&v).unwrap();
        assert_eq!(
            a.filter,
            vec!["AUTH-01".to_string(), "STREAM-02".to_string()]
        );
    }

    #[test]
    fn flags_and_numeric_options() {
        let mut v = base();
        v.extend([
            "--quick",
            "--strict",
            "--fixture-port",
            "8080",
            "--prefix",
            "/greader",
        ]);
        let a = args(&v).unwrap();
        assert!(a.quick && a.strict);
        assert_eq!(a.fixture_port, 8080);
        assert_eq!(a.prefix, "/greader");
    }

    #[test]
    fn unknown_arg_and_bad_number_are_errors() {
        let mut v = base();
        v.push("--nope");
        assert!(args(&v).unwrap_err().contains("unknown argument"));
        let mut v = base();
        v.extend(["--fixture-port", "abc"]);
        assert!(args(&v).unwrap_err().contains("bad --fixture-port"));
    }

    #[test]
    fn missing_value_is_an_error() {
        let mut v = base();
        v.push("--label");
        assert!(args(&v).unwrap_err().contains("missing value"));
    }

    #[test]
    fn help_and_version_shortcircuit_without_required_args() {
        for flag in ["-h", "--help"] {
            assert!(matches!(parse_cli(&[flag.to_string()]), Ok(Cli::Help)));
        }
        for flag in ["-v", "--version"] {
            assert!(matches!(parse_cli(&[flag.to_string()]), Ok(Cli::Version)));
        }
        // they win even mixed with other flags / missing required args
        assert!(matches!(
            parse_cli(&["--quick".to_string(), "--version".to_string()]),
            Ok(Cli::Version)
        ));
        // a normal invocation still parses to Run
        let v: Vec<String> = base().iter().map(|s| s.to_string()).collect();
        assert!(matches!(parse_cli(&v), Ok(Cli::Run(_))));
    }

    #[test]
    fn version_string_is_name_plus_crate_version() {
        assert_eq!(
            version(),
            format!("greader-compat-checker {}", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn help_text_is_standard() {
        let h = help();
        assert!(h.contains("Usage:"));
        assert!(h.contains("greader-compat-checker"));
        assert!(h.contains(env!("CARGO_PKG_VERSION")));
        assert!(h.contains("-h, --help"));
        assert!(h.contains("-v, --version"));
        assert!(h.contains("--base-url"));
        assert!(h.contains("Exit codes:"));
        assert!(h.contains("Example:"));
    }
}
