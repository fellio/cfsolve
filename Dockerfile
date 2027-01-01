# syntax=docker/dockerfile:1.7
FROM rust:1-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential \
    ca-certificates \
    clang \
    cmake \
    libclang-dev \
    nasm \
    pkg-config \
    python3 \
  && rm -rf /var/lib/apt/lists/*

WORKDIR /src

COPY .cargo ./.cargo
COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
COPY data ./data
COPY profiles ./profiles

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    CARGO_PROFILE_RELEASE_LTO=thin \
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
    cargo build --release --locked --bin cf-server \
  && install -D -m 0755 target/release/cf-server /out/cf-server

FROM gcr.io/distroless/cc-debian12:nonroot AS base

WORKDIR /app

ENV CF_LISTEN=0.0.0.0:8080 \
    CF_CONCURRENCY=2

COPY --from=builder /out/cf-server /app/cf-server

USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/app/cf-server"]

FROM base AS profile

ARG PROFILE=mac

COPY profiles/${PROFILE}/ /app/profiles/${PROFILE}/
ENV CF_MACHINE=/app/profiles/${PROFILE}
