import java.util.Properties
import java.io.FileInputStream
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    // Kotlin is compiled by the Android Gradle Plugin itself (built-in Kotlin).
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android Gradle plugin.
    id("dev.flutter.flutter-gradle-plugin")
}

// UnifiedPush and secure storage use the same Tink classes. Select the Android
// artifact consistently instead of packaging duplicate desktop/Android classes.
configurations.configureEach {
    resolutionStrategy {
        force("com.google.crypto.tink:tink-android:1.23.0")
        dependencySubstitution {
            substitute(module("com.google.crypto.tink:tink")).using(module("com.google.crypto.tink:tink-android:1.23.0"))
        }
    }
}

// P0-05: release signing material comes from android/key.properties.
// The file is intentionally NOT committed (it points at a keystore). If it is
// missing we fall back to the debug key only so `flutter build apk --release`
// still works for contributors; CI and stores use the real keystore.
val keystorePropertiesFile = rootProject.file("key.properties")
val keystoreProperties = Properties()
val hasReleaseKeystore = keystorePropertiesFile.exists()
if (hasReleaseKeystore) {
    FileInputStream(keystorePropertiesFile).use { keystoreProperties.load(it) }
}

android {
    namespace = "org.fedi3.client"
    // flutter_local_notifications 23 and androidx.core 1.19 need the API 37
    // headers; this changes neither targetSdk nor minSdk.
    compileSdk = maxOf(flutter.compileSdkVersion, 37)
    ndkVersion = flutter.ndkVersion

    compileOptions {
        isCoreLibraryDesugaringEnabled = true
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "org.fedi3.client"
        minSdk = maxOf(flutter.minSdkVersion, 24)
        targetSdk = flutter.targetSdkVersion
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    signingConfigs {
        if (hasReleaseKeystore) {
            create("release") {
                keyAlias = keystoreProperties.getProperty("keyAlias")
                keyPassword = keystoreProperties.getProperty("keyPassword")
                storeFile = keystoreProperties.getProperty("storeFile")?.let { file(it) }
                storePassword = keystoreProperties.getProperty("storePassword")
            }
        }
    }

    buildTypes {
        release {
            signingConfig = if (hasReleaseKeystore) {
                signingConfigs.getByName("release")
            } else {
                // Fallback ONLY when android/key.properties is absent.
                signingConfigs.getByName("debug")
            }
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

flutter {
    source = "../.."
}

dependencies {
    // Themes in res/values*/styles.xml, required by local_auth.
    implementation("androidx.appcompat:appcompat:1.7.1")
    // Converts videos before they are sent (VideoCompressor.kt).
    implementation("androidx.media3:media3-transformer:1.11.1")
    implementation("androidx.media3:media3-effect:1.11.1")
    // Wakeups (PushWake.kt): the connector of UnifiedPush, and Google as one of its
    // services. The second talks to the Play Services of the phone over Web Push: no
    // library of Google, no Firebase project and no key inside the app.
    implementation("org.unifiedpush.android:connector:3.3.5")
    implementation("org.unifiedpush.android:embedded-fcm-distributor:3.1.0")
    coreLibraryDesugaring("com.android.tools:desugar_jdk_libs:2.1.5")
}
