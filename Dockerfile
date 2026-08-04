# syntax=docker/dockerfile:1
#
# Runtime image for the `api` binary. Staging/production Compose and Caddy
# configuration live in a separate infrastructure repository — this image
# only builds and runs the Rust process itself.
#
# APP_ENV is never set here and must always be supplied explicitly by
# whatever runs this image (see .env.staging.example / .env.production.example).

# `rust:*-slim` (not a "no C toolchain" image) is required here: sqlx's
# `runtime-tokio-rustls` avoids OpenSSL, but its `ring` dependency still
# compiles C, so a C compiler must stay available in this stage.
FROM rust:1-slim-bookworm AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY crates crates

RUN cargo build --release --locked -p api

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --uid 10001 --shell /usr/sbin/nologin appuser

COPY --from=builder /app/target/release/api /usr/local/bin/api

USER appuser
EXPOSE 8080
STOPSIGNAL SIGTERM

ENTRYPOINT ["/usr/local/bin/api"]
