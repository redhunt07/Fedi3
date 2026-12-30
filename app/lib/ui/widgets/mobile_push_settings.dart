import 'package:material_ui/material_ui.dart';
import '../../services/mobile_push_service.dart';
import '../../l10n/l10n_ext.dart';
import 'settings_group.dart';

class MobilePushSettings extends StatefulWidget {
  const MobilePushSettings({super.key});
  @override
  State<MobilePushSettings> createState() => _MobilePushSettingsState();
}

class _MobilePushSettingsState extends State<MobilePushSettings> {
  bool busy = false;
  String? error;
  @override
  Widget build(BuildContext context) {
    final service = MobilePushService.instance;
    final it = context.l10n.localeName == 'it';
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      SettingsSwitch(
          icon: Icons.notifications_none_rounded,
          title: it ? 'Notifiche push' : 'Push notifications',
          subtitle: it
              ? 'Usa il servizio di Apple (APNs). Richiede un provider configurato sul relay.'
              : 'Uses Apple\'s service (APNs). Requires a configured relay provider.',
          value: service.enabled,
          onChanged: busy ? null : (value) => _change(value)),
      ValueListenableBuilder(
          valueListenable: service.status,
          builder: (context, value, _) => _label(value, it).isEmpty
              ? const SizedBox.shrink()
              : Padding(
                  padding: const EdgeInsets.fromLTRB(16, 0, 16, 12),
                  child: Text(_label(value, it)),
                )),
      if (error != null)
        Text(error!,
            style: TextStyle(color: Theme.of(context).colorScheme.error)),
      if (busy) const LinearProgressIndicator(),
    ]);
  }

  String _label(String value, bool it) {
    switch (value) {
      case 'registered':
        return it ? 'Registrazione attiva' : 'Registration active';
      case 'registering':
        return it ? 'Registrazione in corso…' : 'Registering…';
      case 'disabled':
        return it ? 'Disattivate' : 'Disabled';
      case 'relay_registration_pending':
        return it
            ? 'Rinnovo sul relay in attesa. Riproverà alla riapertura.'
            : 'Relay renewal pending. Retries when the app resumes.';
      case 'revocation_pending':
        return it
            ? 'Revoca sul relay in attesa. Riprova prima di cambiare account.'
            : 'Relay revocation pending. Retry before switching accounts.';
      case '':
        return '';
      default:
        return it
            ? 'Servizio temporaneamente non disponibile. Riprova.'
            : 'Service temporarily unavailable. Retry.';
    }
  }

  Future<void> _change(bool value) async {
    setState(() {
      busy = true;
      error = null;
    });
    try {
      final service = MobilePushService.instance;
      if (value) {
        await service.enable();
      } else {
        await service.disable();
      }
    } catch (_) {
      if (mounted) {
        error = context.l10n.localeName == 'it'
            ? 'Registrazione non riuscita: verifica la configurazione push del relay.'
            : 'Registration failed: check the relay push configuration.';
      }
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }
}
