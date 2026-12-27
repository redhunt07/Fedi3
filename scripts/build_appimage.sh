#!/usr/bin/env bash
set -euo pipefail

profile="${1:-release}"
case "$profile" in
  release|debug) ;;
  *)
    echo "Usage: $0 [release|debug]"
    exit 2
    ;;
esac

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
app_dir="$repo_root/app"
bundle_dir="$app_dir/build/linux/x64/$profile/bundle"
appdir="$repo_root/dist/AppDir"
appimage_out="${FEDI3_APPIMAGE_OUT:-$repo_root/dist/Fedi3-${profile}-x86_64.AppImage}"
icon_src="$app_dir/web/icons/Icon-512.png"
desktop_src="$repo_root/deploy/appimage/fedi3.desktop"
# shellcheck source=lib/appimage_host_libs.sh
source "$repo_root/scripts/lib/appimage_host_libs.sh"

if ! command -v flutter >/dev/null 2>&1; then
  echo "Missing command: flutter"
  exit 1
fi

if [[ ! -f "$repo_root/scripts/build_core.sh" ]]; then
  echo "Missing scripts/build_core.sh"
  exit 1
fi

prebuilt_core="${FEDI3_CORE_PREBUILT:-}"
if [[ -n "$prebuilt_core" ]]; then
  [[ -f "$prebuilt_core" ]] || { echo "Missing prebuilt core: $prebuilt_core"; exit 1; }
  cp -f "$prebuilt_core" "$app_dir/libfedi3_core.so"
else
  bash "$repo_root/scripts/build_core.sh" "$profile"
fi

# flutter_zxing (the QR scanner) declares Linux support and compiles its bundled
# zxing-cpp from source. That C++20 std::ranges code does not build under the
# GCC 12 / libstdc++ 12 toolchain on our oldest supported target (Ubuntu 22.04),
# and switching to a newer GCC would pull a newer libstdc++ into the AppImage and
# regress portability (we deliberately use the host C++ runtime; see
# scripts/lib/appimage_host_libs.sh). The scanner is only ever shown on
# Android/iOS -- every call site gates on defaultTargetPlatform/Platform.is*
# {Android,iOS} -- and the previous scanner (mobile_scanner) never declared Linux
# either, so Linux desktop never had a camera scanner. We therefore drop
# flutter_zxing's Linux platform before building, mirroring mobile_scanner, so
# Flutter skips its native build on Linux. This changes nothing on Android,
# Windows or macOS, and no runtime behaviour on Linux. See docs/distribution.md.
drop_flutter_zxing_linux() {
  local roots=() root p
  roots+=("${PUB_CACHE:-$HOME/.pub-cache}")
  [[ -n "${FLUTTER_ROOT:-}" ]] && roots+=("$FLUTTER_ROOT/.pub-cache")
  for root in "${roots[@]}"; do
    [[ -d "$root" ]] || continue
    while IFS= read -r -d '' p; do
      grep -qE '^      linux:[[:space:]]*$' "$p" || continue
      awk '
        /^      linux:[[:space:]]*$/ { skip = 1; next }
        skip == 1 { if ($0 ~ /^        /) next; skip = 0 }
        { print }
      ' "$p" > "$p.fedi3.tmp" && mv "$p.fedi3.tmp" "$p"
      if grep -qE '^      linux:[[:space:]]*$' "$p"; then
        echo "Failed to drop flutter_zxing Linux platform from $p" >&2
        exit 1
      fi
      echo "Excluded flutter_zxing from the Linux build: $p"
    done < <(find "$root" -type f -path '*flutter_zxing-*/pubspec.yaml' -print0 2>/dev/null)
  done
}

(
  cd "$app_dir"
  # Populate the pub cache so the plugin pubspec exists, drop its Linux platform,
  # then re-resolve so .flutter-plugins-dependencies is regenerated without it.
  flutter pub get
  drop_flutter_zxing_linux
  flutter pub get
  flutter build linux --"$profile"
)

if [[ ! -d "$bundle_dir" ]]; then
  echo "Missing bundle dir: $bundle_dir"
  exit 1
fi

rm -rf "$appdir"
mkdir -p "$appdir/usr"
if [[ ! -s "$bundle_dir/lib/libcnativeapi.so" ]]; then
  echo "Missing desktop native assets: $bundle_dir/lib/libcnativeapi.so" >&2
  exit 1
fi
cp -a "$bundle_dir/." "$appdir/usr/"

mkdir -p "$appdir/usr/lib"
if [[ -n "$prebuilt_core" ]]; then
  cp -f "$prebuilt_core" "$appdir/usr/lib/libfedi3_core.so"
elif [[ -f "$repo_root/target/$profile/libfedi3_core.so" ]]; then
  cp -f "$repo_root/target/$profile/libfedi3_core.so" "$appdir/usr/lib/libfedi3_core.so"
elif [[ -f "$app_dir/libfedi3_core.so" ]]; then
  cp -f "$app_dir/libfedi3_core.so" "$appdir/usr/lib/libfedi3_core.so"
fi

# Bundle libmpv when available (Arch ships .so.2, Ubuntu ships .so.1).
mpv_dirs=(/usr/lib /usr/lib64 /usr/lib/x86_64-linux-gnu)
found_mpv=0
for dir in "${mpv_dirs[@]}"; do
  if [[ -f "$dir/libmpv.so.1" ]]; then
    cp -f "$dir/libmpv.so.1" "$appdir/usr/lib/libmpv.so.1"
    found_mpv=1
  fi
  if [[ -f "$dir/libmpv.so.2" ]]; then
    cp -f "$dir/libmpv.so.2" "$appdir/usr/lib/libmpv.so.2"
    ln -sf libmpv.so.2 "$appdir/usr/lib/libmpv.so.1"
    found_mpv=1
  fi
done
if [[ "$found_mpv" -eq 0 ]]; then
  echo "libmpv not found on build host. Install libmpv1 (Ubuntu/Debian) or mpv (Arch) and retry."
  exit 1
fi

if [[ -f "$icon_src" ]]; then
  cp -f "$icon_src" "$appdir/fedi3.png"
fi
if [[ -f "$desktop_src" ]]; then
  cp -f "$desktop_src" "$appdir/fedi3.desktop"
fi

cat > "$appdir/AppRun" <<'EOF'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/usr/lib:${LD_LIBRARY_PATH:-}"
export GDK_BACKEND="${GDK_BACKEND:-x11}"
export WEBKIT_DISABLE_COMPOSITING_MODE="${WEBKIT_DISABLE_COMPOSITING_MODE:-1}"
export LIBGL_DRI3_DISABLE="${LIBGL_DRI3_DISABLE:-1}"
# Flutter 3.50.0 renders Linux content shifted by half a window on NVIDIA
# proprietary EGL because glBlitFramebuffer is blocklisted there. The Linux
# runner in app/linux/runner/main.cc selects the Mesa EGL vendor (zink when
# Vulkan is available, llvmpipe otherwise) before GTK starts, so the launcher
# only forwards explicit user choices; the engine fix ships in Flutter 3.50.1.
export GTK_MODULES="${GTK_MODULES:-}"
export NO_AT_BRIDGE="${NO_AT_BRIDGE:-1}"
export GTK_IM_MODULE="${GTK_IM_MODULE:-gtk-im-context-simple}"
export GIO_USE_VFS="${GIO_USE_VFS:-local}"
args=()
if [[ "${FEDI3_SOFTWARE_RENDERING:-1}" == "1" ]]; then
  args+=(--enable-software-rendering)
fi
exec "$HERE/usr/fedi3" "${args[@]}" "$@"
EOF
chmod +x "$appdir/AppRun"

resolve_lib_path() {
  local name="$1"
  local path=""
  path="$(ldconfig -p 2>/dev/null | awk -v n="$name" '$1==n {print $4; exit}')"
  if [[ -z "$path" ]]; then
    for dir in /usr/lib /usr/lib64 /usr/lib/x86_64-linux-gnu /lib /lib64; do
      if [[ -f "$dir/$name" ]]; then
        path="$dir/$name"
        break
      fi
    done
  fi
  if [[ -n "$path" && -f "$path" ]]; then
    echo "$path"
    return 0
  fi
  return 1
}

bundle_all_deps() {
  local changed=1
  while [[ "$changed" -eq 1 ]]; do
    changed=0
    while IFS= read -r bin; do
      local deps
      deps="$(ldd "$bin" 2>/dev/null | awk '/=>/ {print $1, $3}')" || true
      while read -r name path; do
        [[ -z "$name" ]] && continue
        if appimage_uses_host_library "$name"; then
          continue
        fi
        if [[ "$path" == "not" ]]; then
          if resolve_lib_path "$name" >/dev/null; then
            local src
            src="$(resolve_lib_path "$name")"
            cp -f "$src" "$appdir/usr/lib/$name"
            changed=1
          else
            echo "Warning: unable to resolve missing library: $name"
          fi
          continue
        fi
        if [[ -n "$path" && -f "$path" && "$path" != "$appdir"* ]]; then
          local base
          base="$(basename "$path")"
          if appimage_uses_host_library "$base"; then
            continue
          fi
          if [[ ! -f "$appdir/usr/lib/$base" ]]; then
            cp -f "$path" "$appdir/usr/lib/$base"
            changed=1
          fi
        fi
      done <<< "$deps"
    done < <(find "$appdir/usr" -type f \( -name "fedi3" -o -name "*.so*" \))
  done
}

bundle_all_deps

# The Flutter bundle can already contain libraries before dependency discovery.
# Apply the same policy to those files, too, including SONAME symlinks.
for bundled_lib in "$appdir/usr/lib/"*; do
  [[ -f "$bundled_lib" || -L "$bundled_lib" ]] || continue
  if appimage_uses_host_library "$(basename "$bundled_lib")"; then
    rm -f "$bundled_lib"
  fi
done

chmod -R a+rX "$appdir/usr/lib"
chmod a+rx "$appdir/usr/fedi3"

appimagetool_bin="${APPIMAGETOOL:-$repo_root/.cache/appimagetool-x86_64.AppImage}"
if [[ ! -x "$appimagetool_bin" ]] || head -n 1 "$appimagetool_bin" | grep -qi "not found"; then
  mkdir -p "$repo_root/.cache"
  curl -L -o "$appimagetool_bin" \
    https://github.com/AppImage/AppImageKit/releases/download/continuous/appimagetool-x86_64.AppImage
  chmod +x "$appimagetool_bin"
fi

mkdir -p "$repo_root/dist"
# Replace atomically: the previous AppImage may still be running.
appimage_tmp="${appimage_out}.tmp.$$"
trap 'rm -f "$appimage_tmp"' EXIT
APPIMAGE_EXTRACT_AND_RUN=1 "$appimagetool_bin" "$appdir" "$appimage_tmp"
mv -f "$appimage_tmp" "$appimage_out"
echo "AppImage created: $appimage_out"
