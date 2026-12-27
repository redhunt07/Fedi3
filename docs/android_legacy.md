# Legacy Android compatibility — Redmi 7 (onclite)

The Redmi 7 shipped with Android 9 (API 28), a Snapdragon 632 ARM64 CPU,
720×1520 display and 2–4 GB RAM. Verify the operating system ABI: a 64-bit CPU
does not guarantee a 64-bit Android userspace.

## Diagnose the physical phone without deleting data

Enable USB debugging, authorize the PC, then run:

```bash
adb devices -l
adb shell getprop ro.product.model
adb shell getprop ro.build.version.release
adb shell getprop ro.build.version.sdk
adb shell getprop ro.product.cpu.abilist
adb shell getprop ro.product.cpu.abilist64
adb shell dumpsys package org.fedi3.client | grep -E 'versionName|versionCode|primaryCpuAbi'
adb shell am start -W -n org.fedi3.client/.MainActivity
adb logcat -d -s AndroidRuntime flutter linker libc
```

- `INSTALL_FAILED_NO_MATCHING_ABIS`: select the APK for an ABI supported by
  the installed operating system.
- `INSTALL_FAILED_OLDER_SDK`: the firmware is below the package's minimum
  API 24 (Android 7).
- `INSTALL_FAILED_UPDATE_INCOMPATIBLE`: verify the signing certificate. Do
  not uninstall an existing identity or unsaved data.
- `INSTALL_FAILED_VERSION_DOWNGRADE`: check the versionCode, including Flutter's
  ABI offsets (ARM32 +1000, ARM64 +2000, x86_64 +4000). Do not force a downgrade.
- If installation succeeds but startup fails, collect logcat: the API and ABI
  alone do not identify GPU, memory or native runtime errors.

## Build

```bash
bash scripts/build_android.sh release armeabi-v7a
# Or build all APKs:
bash scripts/build_android.sh release
```

Rust is built for `armv7-linux-androideabi` using NDK API 24
(`armv7a-linux-androideabi24-clang`) and Flutter targets `android-arm`.
No features or minimum API requirements are removed. The package check
validates core, Flutter, media and WebRTC ELF libraries. Use the existing
release signing certificate.

## Regression VM

```bash
bash scripts/android_legacy_avd.sh 28
"$HOME/Android/Sdk/emulator/emulator" -avd Fedi3_Redmi7_API28 -no-snapshot
# In another terminal, with the emulator running:
ANDROID_SERIAL=emulator-5554 bash scripts/android_legacy_smoke.sh \
  app/build/app/outputs/flutter-apk/app-x86_64-release.apk
```

Repeat with API 29 for Android 10. The AOSP x86_64 AVD models the API, display
resolution and 2 GB RAM, not MIUI, Snapdragon or Adreno. CI checks Android 9
startup. ARM32 execution still needs verification on a compatible physical
phone; the x86_64 smoke test does not certify ARM libraries.

Before publication, verify installation/update without removing data, cold
startup, profile, core, media, chat, calls and memory usage on a physical
device. Do not publish unverified APKs.
