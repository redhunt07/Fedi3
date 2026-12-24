#!/usr/bin/env python3
"""Validate the starter packs (starter-packs/starter_packs.json)."""
import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / 'starter-packs/starter_packs.json'
HANDLE = re.compile(r'^[A-Za-z0-9_.-]{1,64}@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$')


class StarterPacks(unittest.TestCase):
    def test_bundled_copy_matches(self):
        bundled = ROOT / 'app/assets/starter_packs.json'
        self.assertEqual(json.loads(SOURCE.read_text()), json.loads(bundled.read_text()))

    def test_format(self):
        data = json.loads(SOURCE.read_text())
        self.assertEqual(data['schema'], 'fedi3-starter-packs/v1')
        ids = [pack['id'] for pack in data['packs']]
        self.assertEqual(len(ids), len(set(ids)))
        seen = set()
        for pack in data['packs']:
            with self.subTest(pack=pack['id']):
                for field in ('title', 'description'):
                    self.assertEqual(set(pack[field]), {'en', 'it'})
                    self.assertTrue(all(v.strip() for v in pack[field].values()))
                self.assertTrue(2 <= len(pack['accounts']) <= 12)
                for account in pack['accounts']:
                    self.assertRegex(account, HANDLE)
                    self.assertNotIn(account.lower(), seen)
                    seen.add(account.lower())


if __name__ == '__main__':
    unittest.main()
