/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

/// Public Ed25519 keys that can sign a release of the app. The second one is
/// kept offline and takes over if the first is lost or stolen.
///
/// `scripts/sign_release.py` reads them from here.
const releaseKeys = [
  'k7iO9LIewFa7tqwkLbD8XuYv11ktTrOM8u+LRWc3uwo=',
  'rBfQaEYmfBjkwyHlog1JmwWjRcVzETjKlhgpYbEovS0=',
];
