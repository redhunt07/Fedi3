- Relays: the app no longer says that the relay has not answered for hours when it was the
  device that was off, and the notice leaves as soon as the relay answers.
- Conversations: the earlier posts are now read also from servers that answer only to signed
  requests. When one is missing the page says whether it was deleted or is not public, or
  whether its server is not answering, and then offers to try again.
- Fediverse: activities signed only in the newer way (RFC 9421), as those of Loops, are now
  accepted. Before, the relay queued them and the device refused them for ever.
- Relay: the public posts of someone whose device is offline or does not answer are still
  readable, from the copy that the device published. Before, other servers got an error.
- P2P: devices that do not answer are tried at growing intervals, up to five minutes. Before,
  one app could ask a relay for the same absent device every few seconds.
- Relay behind a CDN: `FEDI3_TRUSTED_PROXIES` and `FEDI3_CLIENT_IP_HEADERS` give the relay the
  real address of a visitor, so its limits no longer stop unrelated servers together.
