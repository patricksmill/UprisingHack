use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::channel;

use uprising_relay::{config, open, status};

const USAGE: &str = "usage: uprising-relay --config <file> [--check | --health | --metrics]

  --config <file>  the rooms to open, see config/example.toml
  --check          read the config, open nothing
  --health         ask the relay running with this config how it is
  --metrics        the same for its numbers

RUST_LOG sets how much is logged (info unless set). Ctrl+C closes the rooms.";

fn main() -> ExitCode {
    uprising_relay::logging::start();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("uprising-relay: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut path = None;
    let mut check = false;
    let mut ask = None;
    let mut arguments = std::env::args_os().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--config") => path = arguments.next().map(PathBuf::from),
            Some("--check") => check = true,
            Some("--health") => ask = Some("/health"),
            Some("--metrics") => ask = Some("/metrics"),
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
    if let Some(path) = ask {
        let status = config.status.ok_or("the config has no [status]")?;
        let (works, text) = status::ask(&status, path)?;
        print!("{text}");
        return works.then_some(()).ok_or_else(|| "it is not well".into());
    }
    if check {
        let rooms = config.rooms.len();
        let service = if config.service.is_some() {
            " and a service"
        } else {
            ""
        };
        println!("{rooms} rooms{service}, config ok");
        return Ok(());
    }

    let (stop, stopped) = channel();
    ctrlc::set_handler(move || {
        let _ = stop.send(());
    })
    .map_err(|error| format!("could not listen for Ctrl+C, {error}"))?;

    let open = open(&path, config)?;
    println!("ready");
    let _ = stopped.recv();
    log::info!("closing {} listeners", open.rooms.len());
    Ok(())
}
