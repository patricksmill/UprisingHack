//! The programs' log. `RUST_LOG` sets how much there is, but never shows what
//! the HTTP client sends: at its finest that has every token in it.

use log::{Level, Log, Metadata, Record};

struct Careful(env_logger::Logger);

impl Log for Careful {
    fn enabled(&self, metadata: &Metadata) -> bool {
        let chatty = metadata.target().starts_with("ureq") && metadata.level() > Level::Warn;
        !chatty && self.0.enabled(metadata)
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            self.0.log(record);
        }
    }

    fn flush(&self) {
        self.0.flush();
    }
}

/// Starts it, at info unless `RUST_LOG` says otherwise.
pub fn start() {
    let logger =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).build();
    let level = logger.filter();
    if log::set_boxed_logger(Box::new(Careful(logger))).is_ok() {
        log::set_max_level(level);
    }
}
