FROM ubuntu:22.04

ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update -qq && apt-get install -y -qq \
    libwebkit2gtk-4.1-dev \
    build-essential \
    curl \
    wget \
    file \
    unzip \
    libxdo-dev \
    libssl-dev \
    libayatana-appindicator3-dev \
    librsvg2-dev \
    patchelf \
    rpm \
    pkg-config \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

ENV PATH="/root/.cargo/bin:${PATH}"
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable --profile minimal \
    && curl -fsSL https://github.com/tauri-apps/tauri/releases/download/tauri-cli-v2.5.0/cargo-tauri-x86_64-unknown-linux-gnu.tgz | tar -xz -C /root/.cargo/bin \
    && chmod +x /root/.cargo/bin/cargo-tauri

RUN mkdir -p /opt/seaow-playback \
    && curl -fsSL https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux -o /opt/seaow-playback/yt-dlp \
    && chmod 0755 /opt/seaow-playback/yt-dlp \
    && curl -fsSL https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip -o /tmp/deno.zip \
    && unzip -q -o /tmp/deno.zip -d /opt/seaow-playback \
    && chmod 0755 /opt/seaow-playback/deno \
    && rm -f /tmp/deno.zip
