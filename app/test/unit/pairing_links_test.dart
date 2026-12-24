import 'package:fedi3/services/pairing_links.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('an offer and a request survive the QR and are not confused', () {
    final code = PairingLinks.newCode();
    final offer = PairingLinks.offer(
            relayBase: 'https://relay.example.test:8443', code: code)
        .toString();
    final request = PairingLinks.request(code).toString();
    expect(PairingLinks.parseOffer(' $offer\n'),
        (relayBase: 'https://relay.example.test:8443', code: code));
    expect(PairingLinks.parseRequest(request), code);
    expect(PairingLinks.parseOffer(request), isNull);
    expect(PairingLinks.parseRequest(offer), isNull);
  });

  test('a weak or foreign code is refused', () {
    expect(PairingLinks.parseRequest('fedi3://link?code=1234'), isNull);
    expect(PairingLinks.parseRequest('https://example.test/link'), isNull);
    expect(PairingLinks.parseOffer('fedi3://pair?code=abc'), isNull);
    expect(PairingLinks.parseOffer('hello'), isNull);
  });
}
