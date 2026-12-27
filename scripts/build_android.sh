#!/usr/bin/env bash
# Build the native core and Flutter client together; avoid APKs missing the core.
set -euo pipefail
profile="${1:-debug}"
case "$profile" in debug|profile|release) ;; *) echo 'Usage: scripts/build_android.sh [debug|profile|release]' >&2; exit 2;; esac
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# Cargo installs into ~/.cargo/bin; a login shell may not have it on PATH, which
# used to leave the APK bundling a stale core library.
export PATH="$HOME/.cargo/bin:$PATH"
# Same for the Flutter SDK: fall back to the default checkout when it is absent.
command -v flutter >/dev/null 2>&1 || export PATH="$HOME/flutter/bin:$PATH"
# AGP lint uses Java 21 APIs. A JDK 17 default makes release lint crash with
# NoSuchMethodError: java.util.List.removeLast(); pick JDK 21 when available.
if [[ -z "${JAVA_HOME:-}" ]]; then
  for candidate in /usr/lib/jvm/java-21-openjdk /usr/lib/jvm/java-21-openjdk-amd64; do
    if [[ -d "$candidate" ]]; then
      export JAVA_HOME="$candidate"
      break
    fi
  done
fi
sdk_root="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
ndk_root="${FEDI3_ANDROID_NDK:-$sdk_root/ndk/28.2.13676358}"
ndk_bin="$ndk_root/toolchains/llvm/prebuilt/linux-x86_64/bin"
[[ -x "$ndk_bin/aarch64-linux-android24-clang" ]] || { echo 'Install Android NDK 28.2.13676358 or set FEDI3_ANDROID_NDK' >&2; exit 2; }
if [[ "$profile" == release && ! -f "$repo_root/app/android/key.properties" ]]; then
  echo 'warning: app/android/key.properties is missing; the release APK uses the debug key.' >&2
fi

# Build every supported ABI by default. A single ABI can be selected for local
# testing without rebuilding the other targets.
case "${2:-all}" in
  all) abis=(armeabi-v7a arm64-v8a x86_64) ;;
  armeabi-v7a|arm64-v8a|x86_64) abis=("$2") ;;
  *) echo "Usage: $0 [debug|profile|release] [all|armeabi-v7a|arm64-v8a|x86_64]" >&2; exit 2 ;;
esac
platforms=()

build_core() {
  local triple="$1"
  local abi="$2"
  local clang_triple="$triple"
  [[ "$triple" != armv7-linux-androideabi ]] || clang_triple=armv7a-linux-androideabi
  local cc="$ndk_bin/${clang_triple}24-clang"
  local lower="${triple//-/_}"
  [[ -x "$cc" ]] || { echo "Missing NDK clang: $cc" >&2; return 2; }
  local upper
  upper="$(printf '%s' "$triple" | tr 'a-z-' 'A-Z_')"
  grep -Fxq "$triple" <<< "$(rustup target list --installed)" || rustup target add "$triple"
  (cd "$repo_root" && \
    PATH="$ndk_bin:$PATH" \
    env "CARGO_TARGET_${upper}_LINKER=$cc" "CC_${lower}=$cc" "AR_${lower}=$ndk_bin/llvm-ar" \
    cargo build --release --target "$triple" -p fedi3_core --lib --locked)
  mkdir -p "$repo_root/app/android/app/src/main/jniLibs/$abi"
  cp "$repo_root/target/$triple/release/libfedi3_core.so" \
    "$repo_root/app/android/app/src/main/jniLibs/$abi/libfedi3_core.so"
}

# Stale ABIs from an earlier profile would otherwise be packaged as well, so a
# release APK could carry emulator-only libraries.
rm -rf "$repo_root/app/android/app/src/main/jniLibs"
for abi in "${abis[@]}"; do
  case "$abi" in
    armeabi-v7a) triple=armv7-linux-androideabi; platform=android-arm ;;
    arm64-v8a) triple=aarch64-linux-android; platform=android-arm64 ;;
    x86_64) triple=x86_64-linux-android; platform=android-x64 ;;
  esac
  build_core "$triple" "$abi"
  platforms+=("$platform")
done

platform_list="$(IFS=,; echo "${platforms[*]}")"
if [[ "$profile" == release ]]; then
  (cd "$repo_root/app" && flutter build apk --release --target-platform "$platform_list" --split-per-abi)
  for abi in "${abis[@]}"; do
    python3 "$repo_root/scripts/verify_android_apk.py" \
      "$repo_root/app/build/app/outputs/flutter-apk/app-$abi-release.apk" "$abi"
  done
else
  (cd "$repo_root/app" && flutter build apk --"$profile" --target-platform "$platform_list")
fi
