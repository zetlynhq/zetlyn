# Zetlyn on a computer that is always on, in Docker (MILESTONE.md M0 0.3): a NAS, a home server.
# Built from this source; kernable comes from its official release, checked (get-kernable.sh).
#
#   docker compose -f docker/compose.yaml up -d --build
#
# The working folder is the volume /data. Zetlyn's page listens on 127.0.0.1:7240 only, so the
# container runs in the host's network and you reach the page through an SSH tunnel (docs/always-on.md).

FROM ubuntu:24.04 AS build
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends \
      ca-certificates curl git build-essential gcc-14 g++-14 cmake clang libclang-dev libssl-dev pkg-config \
    && rm -rf /var/lib/apt/lists/*
# GCC 14: onnxruntime's prebuilt part needs its C++ library (as in CI and release.yml).
ENV CC=gcc-14 CXX=g++-14 CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=gcc-14 CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=gcc-14
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
ENV PATH=/root/.cargo/bin:$PATH
WORKDIR /src
COPY . .
RUN cargo build --release --locked && ./get-kernable.sh

FROM ubuntu:24.04
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends ca-certificates libgomp1 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --create-home --uid 1001 zetlyn \
    && mkdir /data && chown zetlyn /data
COPY --from=build /src/target/release/zetlyn /src/target/release/kernable /usr/local/bin/
USER zetlyn
WORKDIR /data
VOLUME /data
CMD ["zetlyn"]
