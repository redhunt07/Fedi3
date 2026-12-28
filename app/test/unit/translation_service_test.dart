/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/services/translation_service.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

UiPrefs _deeplx(String url) => UiPrefs.defaults().copyWith(
    translationProvider: TranslationProvider.deeplx, translationDeepLxUrl: url);

Future<T> _answering<T>(Object body, Future<T> Function() run) =>
    http.runWithClient(
        run,
        () => MockClient((_) async => http.Response(jsonEncode(body), 200,
            headers: {'content-type': 'application/json; charset=utf-8'})));

void main() {
  const unavailable = TypeMatcher<TranslationUnavailable>();

  test('an address in place of the translation is a refusal', () async {
    // What the public DeepLX answers since it wants a personal key.
    final refused = _answering(
        {'code': 200, 'data': 'https://notice.example/t/111737'},
        () => TranslationService.translate(
            text: 'Good morning everyone',
            targetLang: 'it',
            prefs: _deeplx('https://deeplx.example/translate')));
    await expectLater(refused,
        throwsA(unavailable.having((e) => e.refused, 'refused', true)));
  });

  test('a post that is only an address can be answered with one', () async {
    final result = await _answering(
        {'code': 200, 'data': 'https://a.example/page'},
        () => TranslationService.translate(
            text: 'https://a.example/page',
            targetLang: 'it',
            prefs: _deeplx('https://deeplx.example/translate')));
    expect(result.text, 'https://a.example/page');
  });

  test('a translation is returned as it is', () async {
    final result = await _answering(
        {'code': 200, 'data': 'Buongiorno a tutti', 'source_lang': 'EN'},
        () => TranslationService.translate(
            text: 'Good morning to all',
            targetLang: 'it',
            prefs: _deeplx('https://deeplx.example/translate')));
    expect(result.text, 'Buongiorno a tutti');
    expect(result.detectedSource, 'EN');
  });

  test('nothing is asked when no service is set up', () async {
    final notSetUp = unavailable.having((e) => e.refused, 'refused', false);
    Future<void> ask(UiPrefs prefs) => _answering(
        {'code': 200, 'data': 'x'},
        () => TranslationService.translate(
            text: 'Hello', targetLang: 'it', prefs: prefs));
    // DeepL without a key, DeepLX without an address or with the retired one.
    await expectLater(ask(UiPrefs.defaults()), throwsA(notSetUp));
    await expectLater(ask(_deeplx('')), throwsA(notSetUp));
    await expectLater(ask(_deeplx(retiredDeepLxUrl)), throwsA(notSetUp));
  });
}
