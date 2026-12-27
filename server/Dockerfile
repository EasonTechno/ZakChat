# ZakChat Rust server image (multi-stage, Debian bookworm).
# sqlx migrations are embedded into the binary via `sqlx::migrate!`.

# Static Docker CLI for the worker (runs the agent CLI inside each contact
# sandbox via `docker exec`; the worker is the only service with docker.sock).
ARG DOCKER_CLI_IMAGE=docker:27-cli
ARG RUST_IMAGE=rust:1-bookworm
ARG RUNTIME_IMAGE=debian:bookworm-slim
ARG APT_MIRROR=""
ARG CARGO_MIRROR=""
FROM ${DOCKER_CLI_IMAGE} AS dockercli

FROM ${RUST_IMAGE} AS builder
ARG CARGO_MIRROR=""
RUN if [ -n "$CARGO_MIRROR" ]; then \
      printf '[source.crates-io]\nreplace-with = "mirror"\n[source.mirror]\nregistry = "sparse+%s/"\n' "${CARGO_MIRROR%/}" > /usr/local/cargo/config.toml; \
    fi
WORKDIR /build

COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations

RUN cargo build --release --locked --bin zakchat-server --bin zakchat-gateway

FROM ${RUNTIME_IMAGE} AS runtime
ARG APT_MIRROR=""
RUN if [ -n "$APT_MIRROR" ]; then sed -i "s|http://deb.debian.org|http://${APT_MIRROR}|g; s|http://security.debian.org|http://${APT_MIRROR}|g" /etc/apt/sources.list.d/debian.sources 2>/dev/null || true; fi \
    && apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --uid 10001 zakchat
COPY --from=dockercli /usr/local/bin/docker /usr/local/bin/docker
COPY --from=builder /build/target/release/zakchat-server /usr/local/bin/zakchat-server
COPY --from=builder /build/target/release/zakchat-gateway /usr/local/bin/zakchat-gateway

WORKDIR /app
USER zakchat
ENV APP_HOST=0.0.0.0 \
    APP_PORT=8080
EXPOSE 8080

ENTRYPOINT ["/usr/local/bin/zakchat-server"]
