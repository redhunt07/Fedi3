# Code signing policy

> **Status, 2 January 2027:** the Windows files of Fedi3 are **not** signed with a certificate. Windows
> may warn about an unsigned file or, with Smart App Control on, block it. The release notes will say
> from which version this changes.

## What is signed

- Every release has a list of checksums, `checksums.txt`, signed with the release key of the project.
  The app checks that signature before it installs an update.
- The Android packages are signed with the key of the project.
- The Windows programs built from this repository, `fedi3.exe` and `fedi3_core.dll`, are not signed yet.
  Libraries of other projects in the package keep the signature of their authors, where there is one.
- Only files built by [GitHub Actions](https://github.com/redhunt07/Fedi3/actions) from a public
  commit are published. A file built on someone's computer is never published.
- Every release is approved and signed by hand, one at a time.

## Roles

Fedi3 has one maintainer.

| Role | Who |
| --- | --- |
| Committers and reviewers | [RedHunt07](https://github.com/redhunt07) |
| Approvers | [RedHunt07](https://github.com/redhunt07) |

Changes proposed by others are reviewed by the maintainer before they are merged, as described in
[CONTRIBUTING.md](../CONTRIBUTING.md) and [GOVERNANCE.md](../GOVERNANCE.md).

## Privacy policy

See [Privacy](privacy.md): what leaves the device, towards whom, and when.

## Check a file

- On every system: compare the SHA256 with `checksums.txt` of the
  [release](https://github.com/redhunt07/Fedi3/releases/latest). That list has a signature of the
  project, which the app checks before it installs an update: see [Client updates](updates.md).

## Remove Fedi3 from Windows

The Windows package has no installer and does not change the system settings. Close Fedi3 and delete
its folder. The account, its keys, the settings and the caches are in three other folders:
`%LOCALAPPDATA%\Fedi3`, `%APPDATA%\Fedi3` and `%APPDATA%\FEDI3 Project\fedi3`. Delete them too only if
you have your recovery key or no longer need the account. The device key in Windows Credential Manager
opens nothing without those folders.

## Report a problem

A published file that does something it should not is a security problem: report it as described in
[SECURITY.md](../SECURITY.md).
