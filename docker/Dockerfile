# Local, one-shot build image for BenNovel (Linux AppImage/deb + Android APK).
# Used by docker/build.sh with `docker run --rm`: no server, no ports, nothing runs
# after the build. Ubuntu 22.04 = same glibc as the release workflow's Linux build.
FROM ubuntu:22.04

ARG DEBIAN_FRONTEND=noninteractive

# Tauri Linux build deps, tools the build uses, and Java 17 for Gradle.
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential pkg-config libssl-dev curl wget file unzip zip xz-utils ca-certificates git \
      libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev libxdo-dev patchelf xdg-utils \
      openjdk-17-jdk-headless \
    && rm -rf /var/lib/apt/lists/*

# linuxdeploy (AppImage) is itself an AppImage and needs FUSE, which a container lacks.
ENV APPIMAGE_EXTRACT_AND_RUN=1

# Node 22 (same major as the release workflow).
ARG NODE_VERSION=22.20.0
RUN curl -fsSL "https://nodejs.org/dist/v${NODE_VERSION}/node-v${NODE_VERSION}-linux-x64.tar.xz" \
      | tar -xJ -C /usr/local --strip-components=1 \
    && node --version && npm --version

# Rust stable + the Android targets. CARGO_HOME is moved to a cache volume at run time;
# the rustup proxies stay on PATH here.
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable \
    && rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android

# Android SDK + NDK. Keep NDK_VERSION in step with .github/workflows/release.yml.
ARG ANDROID_CMDLINE_TOOLS=11076708
ARG NDK_VERSION=27.0.12077973
ENV ANDROID_HOME=/opt/android-sdk \
    ANDROID_SDK_ROOT=/opt/android-sdk \
    NDK_HOME=/opt/android-sdk/ndk/${NDK_VERSION} \
    JAVA_HOME=/usr/lib/jvm/java-17-openjdk-amd64
ENV PATH=$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$PATH
RUN mkdir -p "$ANDROID_HOME/cmdline-tools" \
    && curl -fsSLo /tmp/clt.zip "https://dl.google.com/android/repository/commandlinetools-linux-${ANDROID_CMDLINE_TOOLS}_latest.zip" \
    && unzip -q /tmp/clt.zip -d "$ANDROID_HOME/cmdline-tools" \
    && mv "$ANDROID_HOME/cmdline-tools/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest" \
    && rm /tmp/clt.zip \
    && (yes || true) | sdkmanager --licenses > /dev/null \
    && sdkmanager "platform-tools" "platforms;android-35" "build-tools;35.0.0" "ndk;${NDK_VERSION}" > /dev/null \
    && test -f "$NDK_HOME/source.properties"

COPY gradle.properties /opt/bennovel/gradle.properties
COPY entrypoint.sh /opt/bennovel/entrypoint.sh
RUN chmod +x /opt/bennovel/entrypoint.sh

WORKDIR /src
ENTRYPOINT ["/opt/bennovel/entrypoint.sh"]
CMD ["all"]
