# SPDX-License-Identifier: GPL-2.0-or-later
# Build container (Android): the Linux one plus the Android SDK and NDK.
FROM localhost/r36s-installer-build
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends openjdk-17-jdk-headless unzip \
    && rm -rf /var/lib/apt/lists/*
ENV ANDROID_HOME=/opt/android JAVA_HOME=/usr/lib/jvm/java-17-openjdk-amd64 NDK_HOME=/opt/android/ndk/27.2.12479018
RUN curl -fsSL -o /tmp/t.zip https://dl.google.com/android/repository/commandlinetools-linux-11076708_latest.zip \
    && echo "2d2d50857e4eb553af5a6dc3ad507a17adf43d115264b1afc116f95c92e5e258  /tmp/t.zip" | sha256sum -c \
    && mkdir -p /opt/android/cmdline-tools && unzip -q /tmp/t.zip -d /opt/android/cmdline-tools \
    && mv /opt/android/cmdline-tools/cmdline-tools /opt/android/cmdline-tools/latest && rm /tmp/t.zip \
    && yes | /opt/android/cmdline-tools/latest/bin/sdkmanager --licenses >/dev/null \
    && /opt/android/cmdline-tools/latest/bin/sdkmanager "platform-tools" "platforms;android-36" "platforms;android-37.0" "build-tools;36.0.0" "ndk;27.2.12479018" >/dev/null \
    && chmod -R a+rwX /opt/android
RUN rustup target add aarch64-linux-android x86_64-linux-android && chmod -R a+rX /opt/rustup
