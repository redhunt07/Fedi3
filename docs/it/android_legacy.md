# Compatibilità Android legacy — Redmi 7 (onclite)

Il Redmi 7 usa Snapdragon 632 (ARM64), Android 9 in origine (API 28),
schermo 720×1520 e 2–4 GB di RAM. L'ABI del sistema operativo va verificata:
una CPU ARM64 non garantisce che il firmware esponga un'ABI a 64 bit.

## Diagnosi sul telefono (senza cancellare i dati)

Attivare il debug USB, autorizzare il PC e usare:

```bash
adb devices -l
adb shell getprop ro.product.model
adb shell getprop ro.build.version.release
adb shell getprop ro.build.version.sdk
adb shell getprop ro.product.cpu.abilist
adb shell getprop ro.product.cpu.abilist64
adb shell dumpsys package org.fedi3.client | grep -E 'versionName|versionCode|primaryCpuAbi'
adb shell am start -W -n org.fedi3.client/.MainActivity
adb logcat -d -s AndroidRuntime flutter linker libc
```

- `INSTALL_FAILED_NO_MATCHING_ABIS`: scaricare l'APK corrispondente all'ABI
  effettivamente supportata dal telefono.
- `INSTALL_FAILED_OLDER_SDK`: il firmware è sotto al requisito dell'APK
  (minSdk 24, Android 7).
- `INSTALL_FAILED_UPDATE_INCOMPATIBLE`: controllare la firma; non disinstallare
  l'app se contiene identità o dati non salvati.
- `INSTALL_FAILED_VERSION_DOWNGRADE`: controllare il versionCode, inclusi
  gli offset Flutter per ABI (ARM32 +1000, ARM64 +2000, x86_64 +4000).
  Non forzare un downgrade.
- Se si installa ma non parte, raccogliere il logcat; ABI e API da sole non
  identificano problemi di rendering, memoria o crash nativi.

## Compilazione

```bash
bash scripts/build_android.sh release armeabi-v7a
# oppure tutti gli APK:
bash scripts/build_android.sh release
```

La pipeline compila Rust per `armv7-linux-androideabi` con NDK API 24
(`armv7a-linux-androideabi24-clang`) e impacchetta Flutter `android-arm`,
senza modificare l'API minima né disattivare funzionalità.
Verifica la presenza e l'architettura ELF delle librerie core, Flutter,
media e WebRTC. L'APK va firmato con l'identità di release esistente.

## VM di regressione

```bash
bash scripts/android_legacy_avd.sh 28
"$HOME/Android/Sdk/emulator/emulator" -avd Fedi3_Redmi7_API28 -no-snapshot
# In altro terminale, con l'AVD avviato:
ANDROID_SERIAL=emulator-5554 bash scripts/android_legacy_smoke.sh \
  app/build/app/outputs/flutter-apk/app-x86_64-release.apk
```

Ripetere con API 29 per Android 10. L'AVD AOSP x86_64 simula API, risoluzione e
RAM (2 GB), non MIUI, Snapdragon o Adreno. La CI verifica l'avvio su API 28.
L'APK ARM32 deve essere verificato anche su un dispositivo fisico compatibile;
il test x86_64 non certifica l'esecuzione di librerie ARM.

Prima di pubblicare: verificare installazione/aggiornamento senza cancellazione
dati, avvio a freddo, accesso al profilo, core, media, chat, chiamate e consumo
di memoria sul dispositivo fisico. Non pubblicare un APK non verificato.
