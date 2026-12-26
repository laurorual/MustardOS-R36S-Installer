# SPDX-License-Identifier: GPL-2.0-or-later
# Build container (Linux). Ubuntu 22.04: an old glibc, so the binary runs on
# current distributions and in the Flatpak runtime.
FROM docker.io/library/ubuntu:22.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      build-essential ca-certificates curl file git pkg-config xz-utils \
      libwebkit2gtk-4.1-dev librsvg2-dev \
      dosfstools e2fsprogs mtools fdisk patchelf xdg-utils desktop-file-utils wget \
      gcc-mingw-w64-x86-64-posix g++-mingw-w64-x86-64-posix \
    && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:/usr/sbin:/usr/bin:/sbin:/bin
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal -c clippy -c rustfmt -t x86_64-pc-windows-gnu \
    && chmod -R a+rX /opt/rustup /opt/cargo
