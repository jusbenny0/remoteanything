import java.util.Properties

plugins {
    id("com.android.application")
}

// The key lies outside of the repository: file, password and alias in a
// properties file named by REMOTEANYTHING_SIGNING. See docs/ANDROID.md.
val signing = providers.environmentVariable("REMOTEANYTHING_SIGNING").orNull?.let { path ->
    Properties().apply { file(path).inputStream().use(::load) }
}

android {
    namespace = "io.github.jusbenny0.remoteanything"
    compileSdk = 37

    defaultConfig {
        applicationId = "io.github.jusbenny0.remoteanything"
        minSdk = 29
        targetSdk = 36
        versionCode = 13
        versionName = "0.3.2"
    }
    androidResources { localeFilters += listOf("en", "cs") }
    signingConfigs {
        if (signing != null) create("own") {
            storeFile = file(signing.getProperty("file"))
            storePassword = signing.getProperty("password")
            keyAlias = signing.getProperty("alias")
            keyPassword = signing.getProperty("password")
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            signingConfig = signingConfigs.findByName("own")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { buildConfig = true }
}

dependencies {
    implementation("androidx.activity:activity:1.13.1")
    implementation("androidx.core:core:1.20.0")
    implementation("androidx.webkit:webkit:1.17.1")
    implementation("androidx.camera:camera-camera2:1.6.2")
    implementation("androidx.camera:camera-lifecycle:1.6.2")
    implementation("androidx.camera:camera-view:1.6.2")
    implementation("com.google.zxing:core:3.6.0")
    implementation("com.squareup.okhttp3:okhttp:5.5.1")
    testImplementation("com.squareup.okhttp3:mockwebserver3:5.5.1")
    testImplementation("com.squareup.okhttp3:okhttp-tls:5.5.1")
    testImplementation("org.json:json:20261213")
    testImplementation("junit:junit:4.13.2")
}
