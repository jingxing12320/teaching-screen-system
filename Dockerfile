# syntax=docker/dockerfile:1
ARG RUST_VERSION=1.93.1
FROM rust:${RUST_VERSION}-bookworm AS builder
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY backend-rust/Cargo.toml backend-rust/Cargo.toml
COPY backend-rust/src backend-rust/src
RUN cargo build --release --locked --package teaching-screen-server

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 teaching-screen \
    && useradd --uid 10001 --gid 10001 --no-create-home teaching-screen \
    && mkdir -p /app/backend /data \
    && chown 10001:10001 /data
WORKDIR /app
COPY --from=builder /src/target/release/teaching-screen-server /usr/local/bin/teaching-screen-server
COPY ["教学屏幕应用使用说明.md", "/app/教学屏幕应用使用说明.md"]
ENV APP_ROOT=/app \
    DATA_DIR=/data \
    DB_FILE=/data/app.db \
    HOST=0.0.0.0 \
    PORT=3000 \
    RUST_LOG=info
USER 10001:10001
EXPOSE 3000
# The server already handles SIGINT for graceful shutdown.
STOPSIGNAL SIGINT
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --retries=3 \
    CMD curl --fail --silent --show-error http://127.0.0.1:3000/ready || exit 1
ENTRYPOINT ["/usr/local/bin/teaching-screen-server"]
