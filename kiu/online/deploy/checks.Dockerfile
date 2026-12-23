# For tests only, never deploy it: the checks and the made-up sign-ins. It needs the
# game's own room code, so it is built from the root of the repository:
# docker build -f kiu/online/deploy/checks.Dockerfile .
FROM rust:1.99.1-trixie@sha256:8a4e90c7946b74626488b1446f712c0fe0ed1a596cbd3d871684bc9c5433ae07 AS build
WORKDIR /build/kiu/online
COPY crates/zakuro-core/src/room.rs /build/crates/zakuro-core/src/room.rs
COPY kiu/online .
# A proxy is passed as the usual build arguments and a root of its own as the
# secret "build_ca". Neither is declared or kept here.
RUN --mount=type=secret,id=build_ca set -eu; \
    if [ -s /run/secrets/build_ca ]; then \
        cat /etc/ssl/certs/ca-certificates.crt /run/secrets/build_ca > /tmp/roots.pem; \
        export CARGO_HTTP_CAINFO=/tmp/roots.pem; \
    fi; \
    cargo build --release --locked -p uprising-local -p uprising-test-providers; \
    rm -f /tmp/roots.pem

FROM debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
COPY --from=build /build/kiu/online/target/release/uprising-check /build/kiu/online/target/release/uprising-test-providers /usr/local/bin/
USER 10001:10001
ENTRYPOINT ["uprising-check"]
