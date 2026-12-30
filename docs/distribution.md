# Distribution packages

The version lives in `app/pubspec.yaml` as `<version>+<build>`. Android split
APKs derive their version code from the build number: `1000 + build` for
armeabi-v7a, `2000 + build` for arm64-v8a and `4000 + build` for x86_64. In the
commands below replace `<version>` with the release you are packaging. Keep the signing key already trusted
by installed clients. GitHub Actions reads the existing key from repository
secrets; it fails instead of silently publishing with a different key.
Never commit `key.properties`, keystores or operational access notes.

## GitHub release

The release workflow tests Rust, Flutter, PostgreSQL and deployment contracts.
It builds AppImage on Ubuntu 22.04, checks startup on Ubuntu 22.04/24.04, builds
Windows and the Android ABIs, and creates an amd64 Debian binary package.
The `release/v<version>` branch has to match current `main`. After the
required checks the workflow prepares a draft with the assets and their SHA256
checksums, which is signed and published from the maintainer's computer: see
[updates](updates.md).
Manual Flatpak bundles and packaging kits may be attached after verification.

## Android and F-Droid

QR scanning (device pairing, contact verification and invites) uses
`flutter_zxing` (zxing-cpp compiled from source via FFI) on every build — no
Google ML Kit and no Play Services — so the regular APK already carries no
Google dependency for the camera scanner. `scripts/prepare_fdroid.py` is
therefore a no-op kept only for recipe compatibility.
`scripts/build_android_fdroid.sh` compiles one ABI for the source-build path.

Push through Google (`embedded-fcm-distributor`, Apache-2.0) contains no Google
library: it talks to the Play Services of the phone when they are there. Without them
the app uses its own connection to the relay.

The camera scanner is only ever shown on Android and iOS (every call site gates
on the platform). Since `flutter_zxing` 4 its zxing-cpp is compiled on every
platform, Linux included: it builds against the GCC 12 library of Ubuntu 22.04 (clang 16 or newer) and links
libstdc++ statically, so the AppImage stays on the host C++ runtime.

The metadata in `packaging/fdroiddata/org.fedi3.client.yml` is intentionally
**disabled pending review**. Removing ML Kit does not make the whole native
supply chain source-built: media_kit downloads native JARs directly from GitHub releases and needs an
approved provenance/source-build strategy. WebRTC uses Maven artifacts; those
may qualify under the trusted-Maven exception but still need licence and
provenance validation. Prebuilt FLOSS dependencies are not categorically banned. Run the F-Droid scanner and
an isolated offline build before removing `Disabled` or proposing inclusion.
No acceptance by F-Droid is implied by a successful local APK build or lint.

After resolving those blockers, fork fdroiddata, copy the metadata to
`metadata/org.fedi3.client.yml` and propose a merge request. Store text and
screenshots are in `fastlane/metadata/android`. F-Droid normally signs with its
own key. Plan encrypted identity/data export and restore before any signing-key
migration; never uninstall an existing account merely to bypass a signature
mismatch.

References: [inclusion policy](https://f-droid.org/en/docs/Inclusion_Policy/),
[submission guide](https://f-droid.org/en/docs/Submitting_to_F-Droid_Quick_Start_Guide/).

## Arch and derivatives

`packaging/aur/PKGBUILD` builds `fedi3-bin` from the published AppImage and checks
its exact SHA256. Its wrapper executes `/opt/fedi3/AppRun`, preserving the same
rendering/library setup as the tested AppImage. Build as an ordinary user:

```sh
cd packaging/aur
makepkg --printsrcinfo > .SRCINFO
makepkg -f
sudo pacman -U ./fedi3-bin-<version>-1-x86_64.pkg.tar.zst
```

The AUR accepts PKGBUILD/source metadata, not binary packages. Register a
maintainer account and SSH public key, clone
`ssh://aur@aur.archlinux.org/fedi3-bin.git`, copy PKGBUILD and .SRCINFO, commit
and push. Check for an existing package/maintainer first. The prepared recipe
is not an automatic submission to Arch's official repositories or to every
Arch derivative. See [AUR guidelines](https://wiki.archlinux.org/title/AUR_submission_guidelines).

## Debian, Ubuntu and derivatives

`bash scripts/build_deb.sh` packages the verified AppImage into
`dist/fedi3_<version>-1_amd64.deb`, with desktop entry, icon, runtime dependencies
and no maintainer script that removes user data. Run the builder on Debian or
Ubuntu with `dpkg-deb`; CI builds it from the Ubuntu 22.04 AppImage. Users can
install with `sudo apt install ./fedi3_<version>-1_amd64.deb`.

`packaging/debian` is a **source-package scaffold**, not a PPA-ready upload.
It requires a reviewed offline source archive containing vendored Rust crates,
Dart dependencies and the Flutter toolchain; the target builder must also have
Rust >=1.100. Those toolchains are not assumed to exist in stock Ubuntu series.
The rules deliberately fail when the required vendor tree is absent instead
of downloading binaries during an offline Launchpad build.

For a PPA, supply those sources and build dependencies, replace UNRELEASED with
the intended Ubuntu suite, run an isolated `sbuild`, sign the `.dsc`/`.changes`
with the maintainer's OpenPGP key, then upload using `dput`. Launchpad accepts
source packages and rejects prebuilt .deb uploads. A signed independent APT
repository can distribute the binary .deb sooner, once its hosting URL and
repository signing identity have been selected. Neither channel is silently
created or presented as an official Ubuntu repository.

References: [PPA upload](https://ubuntu.com/docs/launchpad/user/how-to/packaging/ppa-package-upload/),
[PPA requirements](https://ubuntu.com/docs/launchpad/user/reference/packaging/ppas/ppa/).

## Flatpak and the desktop menu

The menu entry launches `org.fedi3.client`. Update that installed Flatpak rather
than redirecting its desktop file to an AppImage with a different data location.
Preserve `~/.var/app/org.fedi3.client` and the OS Secret Service. AppImage and
Flatpak have separate application-data directories; switching launchers does
not migrate accounts.

The source manifest in `packaging/flatpak` builds Rust and Flutter inside the
GNOME 50 SDK, using pinned source and mpv 0.41.0. For the local verified bundle,
the same already-built Rust core and installed mpv dependency layer may be reused;
the Flutter binary must be built inside the SDK to match its ABI. A GitHub .flatpak
bundle is not publication on Flathub. Flathub submission still requires its own
manifest review and offline dependency preparation.

### Independent APT repository staging

Use `scripts/build_apt_repo.py --output /path/to/repo --unsigned-preview dist/fedi3_<version>-1_amd64.deb`
to prepare pool/, Packages, Packages.gz and Release for inspection. For hosting,
replace `--unsigned-preview` with `--signing-key YOUR_EXISTING_OPENPGP_KEY`;
the script creates InRelease, Release.gpg and the public archive key. Configure
clients with `signed-by=` pointing at that key. Do not disable APT signature
checks. The preparation archive is not a live repository URL.

A pacman repository preview can be generated with
`repo-add fedi3.db.tar.gz fedi3-bin-<version>-1-x86_64.pkg.tar.zst`.
The release preparation archive contains that index; place the separately
published package beside it. Sign the package and regenerate/sign the database
with the maintainer's OpenPGP key before enabling a public repository.
The preview does not replace an AUR submission or an official Arch repository.
