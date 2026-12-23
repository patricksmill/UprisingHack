use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::channel;

use uprising_service::{config, program};

const USAGE: &str = "usage: uprising-service --config <file> [--check | --make-admin <friend code>]

  --config <file>  see config/service-local.toml
  --check          read the config, open nothing
  --make-admin <friend code>
                   let that account moderate and appoint others, then stop

RUST_LOG sets how much is logged (info unless set). Ctrl+C stops it.";

fn main() -> ExitCode {
    uprising_relay::logging::start();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("uprising-service: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut path = None;
    let mut check = false;
    let mut admin = None;
    let mut arguments = std::env::args_os().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--config") => path = arguments.next().map(PathBuf::from),
            Some("--check") => check = true,
            Some("--make-admin") => {
                let code = arguments.next().and_then(|code| code.into_string().ok());
                admin = Some(code.ok_or("--make-admin takes a friend code")?);
            }
            Some("--help" | "-h") => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(format!("unknown argument\n\n{USAGE}")),
        }
    }
    let path = path.ok_or_else(|| format!("no config given\n\n{USAGE}"))?;
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("could not read {}, {error}", path.display()))?;
    let config = config::parse(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    if check {
        println!("config ok");
        return Ok(());
    }
    if let Some(code) = admin {
        program::make_admin(&path, &config, &code)?;
        println!("done");
        return Ok(());
    }
    let (stop, stopped) = channel();
    ctrlc::set_handler(move || {
        let _ = stop.send(());
    })
    .map_err(|error| format!("could not listen for Ctrl+C, {error}"))?;
    let running = program::open(&path, config)?;
    println!("ready");
    let _ = stopped.recv();
    log::info!("stopping");
    drop(running);
    Ok(())
}
