#!/usr/bin/env bash
# Run only against a disposable emulator or a phone whose app may be updated.
set -euo pipefail
apk="${1:?Usage: $0 APK}"
sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
adb="$sdk/platform-tools/adb"
pkg=org.fedi3.client
"$adb" wait-for-device
for prop in ro.product.model ro.build.version.release ro.build.version.sdk ro.product.cpu.abilist; do
  printf '%s: ' "$prop"
  "$adb" shell getprop "$prop"
done
"$adb" install -r "$apk"
"$adb" shell am force-stop "$pkg"
"$adb" shell am start -W -n "$pkg/.MainActivity"
for ((i=0; i<60; i++)); do
  pid=$("$adb" shell pidof "$pkg" | tr -d '\r' | awk '{print $1}') || true
  if [[ -n "$pid" ]]; then
    logs=$("$adb" logcat --pid="$pid" -d -v brief)
    if grep -Fq 'Fedi3 first frame ready' <<<"$logs"; then
      sleep 3
      [[ "$("$adb" shell pidof "$pkg" | tr -d '\r' | awk '{print $1}')" == "$pid" ]]
      echo "PASS: native core loaded and Flutter first frame rendered"
      exit 0
    fi
  fi
  sleep 2
done
"$adb" logcat -d -t 400 >&2
echo 'FAIL: Flutter startup marker not observed' >&2
exit 1
