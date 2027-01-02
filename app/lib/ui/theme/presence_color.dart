/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/widgets.dart';

import '../../state/peer_presence_store.dart';
import 'ui_tokens.dart';

Color presenceColor(PresenceStatus status) => Color(switch (status) {
      PresenceStatus.online => UiTokens.online,
      PresenceStatus.busy => UiTokens.busy,
      PresenceStatus.afk => UiTokens.away,
      PresenceStatus.offline => UiTokens.offline,
    });
