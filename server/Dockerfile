# syntax=docker/dockerfile:1
# ZakChat Rust server image (multi-stage, Debian bookworm).
# sqlx migrations are embedded into the binary via `sqlx::migrate!`.

FROM rust:1-bookworm AS builder
WORKDIR /build

COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations

RUN cargo build --release --locked --bin zakchat-server --bin zakchat-gateway

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --uid 10001 zakchat
COPY --from=builder /build/target/release/zakchat-server /usr/local/bin/zakchat-server
COPY --from=builder /build/target/release/zakchat-gateway /usr/local/bin/zakchat-gateway

USER zakchat
ENV APP_HOST=0.0.0.0 \
    APP_PORT=8080
EXPOSE 8080

ENTRYPOINT ["/usr/local/bin/zakchat-server"]
