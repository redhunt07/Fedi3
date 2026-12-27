#!/usr/bin/env bash
# AOSP proxy for the Redmi 7 (not MIUI or the Qualcomm GPU).
set -euo pipefail
api="${1:-28}"
case "$api" in 28|29) ;; *) echo "Usage: $0 [28|29]" >&2; exit 2 ;; esac
sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
tools="$sdk/cmdline-tools/latest/bin"
image="system-images;android-$api;google_apis;x86_64"
name="Fedi3_Redmi7_API$api"
export ANDROID_AVD_HOME="${ANDROID_AVD_HOME:-$HOME/.android/avd}"
mkdir -p "$ANDROID_AVD_HOME"
if [[ ! -f "$sdk/system-images/android-$api/google_apis/x86_64/package.xml" ]]; then
  "$tools/sdkmanager" --install "$image"
fi
if [[ ! -f "$ANDROID_AVD_HOME/$name.avd/config.ini" ]]; then
  printf 'no\n' | "$tools/avdmanager" create avd --name "$name" --package "$image"
fi
python3 - "$ANDROID_AVD_HOME/$name.avd/config.ini" <<'PY'
import sys
from pathlib import Path
p = Path(sys.argv[1])
settings = {
    'hw.lcd.width': '720', 'hw.lcd.height': '1520', 'hw.lcd.density': '270',
    'hw.ramSize': '2048', 'hw.cpu.ncore': '4', 'vm.heapSize': '192',
    'disk.dataPartition.size': '8G',
}
lines = [line for line in p.read_text().splitlines()
         if line.split('=', 1)[0].strip() not in settings]
p.write_text('\n'.join(lines + [f'{k}={v}' for k, v in settings.items()]) + '\n')
PY
echo "AVD $name: Android API $api, 2GB RAM, 720x1520; x86_64 AOSP only"
