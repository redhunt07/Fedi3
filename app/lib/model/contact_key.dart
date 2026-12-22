/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

/// The security key of a chat contact, as the core sees it.
class ContactKey {
  const ContactKey({
    required this.actor,
    required this.fingerprint,
    required this.safetyNumber,
    this.verified = false,
    this.wasVerified = false,
    this.changed = false,
  });

  final String actor;
  final String fingerprint;

  /// Sixty digits, the same on both sides when nobody is in between.
  final String safetyNumber;
  final bool verified;

  /// The contact had been verified before the key changed: messages are held
  /// until the new key is accepted.
  final bool wasVerified;
  final bool changed;

  /// Twelve groups of five digits, easy to read aloud.
  List<String> get groups => [
        for (var i = 0; i + 5 <= safetyNumber.length; i += 5)
          safetyNumber.substring(i, i + 5),
      ];

  factory ContactKey.fromJson(Map<String, dynamic> json) => ContactKey(
        actor: json['actor']?.toString() ?? '',
        fingerprint: json['fingerprint']?.toString() ?? '',
        safetyNumber: json['safety_number']?.toString() ?? '',
        verified: json['verified'] == true,
        wasVerified: json['was_verified'] == true,
        changed: json['changed'] == true,
      );
}

enum ContactKeyAction { verify, accept, unverify }

enum SafetyCodeResult {
  match,

  /// The code is of the expected contact, but the keys are not the same.
  mismatch,

  /// The code belongs to somebody else.
  otherContact,

  /// Not a Fedi3 verification code.
  unknown,
}

/// QR code with which two people compare their safety number.
class SafetyCode {
  static String encode({required String number, required String selfActor}) =>
      Uri(scheme: 'fedi3', host: 'verify', queryParameters: {
        'v': '1',
        'n': number,
        'a': selfActor,
      }).toString();

  /// Compares the code shown by the contact with what this device sees.
  static SafetyCodeResult check(String raw, ContactKey contact) {
    final uri = Uri.tryParse(raw.trim());
    if (uri == null ||
        uri.scheme != 'fedi3' ||
        uri.host != 'verify' ||
        uri.queryParameters['v'] != '1') {
      return SafetyCodeResult.unknown;
    }
    final number = uri.queryParameters['n'] ?? '';
    if (number.length == 60 && number == contact.safetyNumber) {
      return SafetyCodeResult.match;
    }
    final actor = uri.queryParameters['a'] ?? '';
    return _normalized(actor) == _normalized(contact.actor)
        ? SafetyCodeResult.mismatch
        : SafetyCodeResult.otherContact;
  }

  static String _normalized(String actor) =>
      actor.trim().replaceAll(RegExp(r'/+$'), '');
}
