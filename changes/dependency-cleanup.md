- Maintenance for 1.0: the Rust and Flutter libraries are brought up to date
  (Rust 1.100.1, Flutter 3.50.4), the build no longer prints warnings from our
  own code, and the libraries that were withdrawn or no longer maintained
  (`chrono` and the old Kyber one among them) are gone.
- QR codes are read with the current scanner of the same free library; on
  Windows and macOS the in-app browser window has the system title bar.
- Android: the app is built with the Kotlin support of the Android Gradle
  Plugin, as the next Flutter versions require.
