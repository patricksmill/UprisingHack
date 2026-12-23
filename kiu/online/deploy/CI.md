# Commands for CI

For whoever owns `.github/workflows/`. Everything runs in `kiu/online`, a workspace of its own that needs nothing from the emulator except
the file `crates/zakuro-core/src/room.rs`. Rust 1.95 or newer and a C compiler. No network besides crates.io, no secrets.
So far this only ran on Windows, with Rust 1.99.1.

Run it when `kiu/online/**` or `crates/zakuro-core/src/room.rs` changes, on Linux and Windows.

```sh
cd kiu/online
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -p uprising-contract -p room-conformance -p uprising-test-providers
cargo test --locked -p uprising-relay
cargo test --locked -p uprising-service
cargo test --locked -p uprising-local
```

The four test commands don't depend on each other and can be separate jobs. One test of the relay is ignored: it only shows how
the game's own server behaves.

The images, on Linux with Docker (BuildKit, Compose 2.20 or newer), as a job of its own:

```sh
kiu/online/deploy/verify.sh
```

It ends with `RESULT: PASS` and 0, or `RESULT: FAIL` and 1, with a line for each step. It publishes nothing.

Measurements are for people, not for CI:

```sh
cargo build --release --locked
python3 deploy/measure.py <empty folder>
```
