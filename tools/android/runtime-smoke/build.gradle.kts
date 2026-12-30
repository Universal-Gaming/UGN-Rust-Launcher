plugins { id("com.android.application") version "8.13.2" }

android {
    namespace = "com.ugnstudios.runtimeprobe"
    compileSdk = 36
    buildToolsVersion = "35.0.0"
    defaultConfig {
        applicationId = "com.ugnstudios.runtimeprobe"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "engineering-only"
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    sourceSets["main"].assets.srcDirs("payload/assets")
    sourceSets["main"].jniLibs.srcDirs("payload/jniLibs")
    packaging.jniLibs.useLegacyPackaging = true
    packaging.jniLibs.keepDebugSymbols += "**/*.so"
    androidResources.noCompress += "so"
    buildTypes.getByName("release") { isMinifyEnabled = false }
}

providers.environmentVariable("UGN_JRE_SMOKE_BUILD_ROOT").orNull?.let {
    layout.buildDirectory.set(file(it))
}
tasks.register("verifyRuntimePayload") {
    doLast {
        check(file("payload/assets/runtime-probe/manifest.json").isFile) {
            "Stage a successfully inspected runtime and compile the Java25 fixture first."
        }
        check(file("payload/assets/runtime-probe/classes/dev/ugnstudios/probe/UgnRuntimeFixture.class").isFile) {
            "The actual --release25 fixture is missing."
        }
    }
}
tasks.matching { it.name == "packageRelease" }.configureEach { dependsOn("verifyRuntimePayload") }
