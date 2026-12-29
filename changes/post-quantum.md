### Security
- Post-quantum for 1.0: everything Fedi3 peers exchange among themselves now uses
  hybrid cryptography only. What a relay keeps for an offline device, P2P mailboxes
  and the WebRTC data channel are encrypted with X25519 + ML-KEM-768 instead of
  RSA; chat messages, published keys and network posts carry an ML-DSA-65
  signature next to the RSA one; relays sign to each other with Ed25519 +
  ML-DSA-65. Classic ActivityPub servers see no difference.
- Calls between a few people encrypt audio and video a second time, with a key
  exchanged through the encrypted chat.
- The old chat format (Kyber768 alone) and its unmaintained library are gone.
  Update the relay first and then every device: a device left on 0.20 no longer
  reads new chat messages until it is updated.
- An account with a recovery key from before the post-quantum one is told at
  start to create a new one, in Security.
- Discovery records without a signature, sent by very old clients, are refused.
