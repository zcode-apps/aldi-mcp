# syntax=docker/dockerfile:1

FROM rust:1-slim-bookworm AS build

RUN apt-get update \
 && apt-get install -y --no-install-recommends pkg-config libssl-dev \
 && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY Cargo.toml Cargo.lock ./
RUN mkdir src && printf 'fn main() {}\n' > src/main.rs \
 && cargo build --release --locked \
 && rm -rf src target/release/deps/aldi_mcp* target/release/aldi-mcp

# touch: COPY behält die Host-mtimes; ohne touch hält Cargo den Stub-Fingerprint
# für aktuell und das Image enthält das leere fn main() aus dem Dependency-Layer.
COPY src ./src
RUN touch src/main.rs && cargo build --release --locked

FROM debian:bookworm-slim

RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates libssl3 \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home-dir /nonexistent --shell /usr/sbin/nologin aldi

COPY --from=build /app/target/release/aldi-mcp /usr/local/bin/aldi-mcp

ENV ALDI_MCP_ADDR=0.0.0.0:8765 \
    RUST_LOG=info

USER aldi
EXPOSE 8765

ENTRYPOINT ["/usr/local/bin/aldi-mcp"]
