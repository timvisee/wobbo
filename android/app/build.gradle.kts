plugins {
    alias(libs.plugins.android)
    alias(libs.plugins.compose)
    alias(libs.plugins.serialization)
}

// The app and the server are released together, with the same version.
val version = providers.fileContents(rootProject.layout.projectDirectory.file("../Cargo.toml")).asText
    .map { Regex("""(?m)^version = "(.+)"$""").find(it)!!.groupValues[1] }

android {
    namespace = "com.timvisee.wobbo"
    // The drawings for the top of projects and all emoji, which the website has too.
    sourceSets.getByName("main").assets.srcDirs("../../web/src/headers", "../../web/src/emoji")
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "com.timvisee.wobbo"
        minSdk = 26
        targetSdk = 37
        versionName = version.get()
        // Such as 10203 for 1.2.3.
        versionCode = versionName!!.substringBefore('-').split('.').fold(0) { all, part -> all * 100 + part.toInt() }.coerceAtLeast(1)
    }

    // See docs/android.md.
    val keystore = providers.environmentVariable("ANDROID_KEYSTORE").orNull
    signingConfigs {
        if (keystore != null) create("release") {
            storeFile = file(keystore)
            storePassword = providers.environmentVariable("ANDROID_KEYSTORE_PASSWORD").get()
            keyAlias = providers.environmentVariable("ANDROID_KEY_ALIAS").orElse("wobbo").get()
            keyPassword = storePassword
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release")
        }
        debug {
            // Next to the released one.
            applicationIdSuffix = ".debug"
        }
        // As fast as a release, to try something on a phone without the signing key.
        create("beta") {
            initWith(getByName("release"))
            applicationIdSuffix = ".beta"
            versionNameSuffix = "-beta"
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += "release"
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging.resources.excludes += "/META-INF/{AL2.0,LGPL2.1}"

    testOptions.unitTests {
        isIncludeAndroidResources = true
        all {
            // These cases are shared with the server and the website.
            it.systemProperty("cases", rootProject.file("../tests").path)
            it.inputs.dir(rootProject.file("../tests"))
            it.maxHeapSize = "3g"
        }
    }
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.material3)
    implementation(libs.compose.ui)
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.compose)
    implementation(libs.lifecycle.process)
    implementation(libs.core.ktx)
    implementation(libs.work)
    implementation(libs.browser)
    implementation(libs.serialization.json)
    implementation(libs.coroutines)
    implementation(libs.okhttp)
    implementation(libs.unifiedpush)
    implementation(libs.reorderable)

    testImplementation(libs.junit)
    testImplementation(libs.robolectric)
    testImplementation(libs.mockwebserver)
    testImplementation(libs.roborazzi)
    testImplementation(libs.roborazzi.compose)
    testImplementation(platform(libs.compose.bom))
    testImplementation(libs.compose.test)
    debugImplementation(libs.compose.test.manifest)
}
