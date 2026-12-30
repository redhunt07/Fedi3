- Android: messages and calls now wake the app when it is closed, with no setup. Google
  only wakes the phone and sees no sender or text. **Settings → Security → Background
  notifications → How news arrives** can switch to a UnifiedPush app, which turns Google
  off, or to the direct connection used so far. Phones without Google services and relays
  that are not updated keep the direct connection.
- Relay: wakes Android phones by itself, with a key it creates at the first use. No push
  gateway or account is needed any more, and
  `FEDI3_RELAY_PUSH_VAPID_PUBLIC_KEY` is no longer read.
