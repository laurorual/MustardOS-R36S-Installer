# SPDX-License-Identifier: GPL-2.0-or-later
# Tests only: an Android phone without a window (scripts/test-android.sh).
FROM localhost/r36s-installer-android
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      libpulse0 libgl1 libnss3 libxcomposite1 libxcursor1 libxi6 libxtst6 libasound2 libx11-xcb1 libxkbfile1 \
    && rm -rf /var/lib/apt/lists/*
RUN /opt/android/cmdline-tools/latest/bin/sdkmanager "emulator" "system-images;android-35;google_apis;x86_64" >/dev/null && chmod -R a+rwX /opt/android/system-images /opt/android/emulator
