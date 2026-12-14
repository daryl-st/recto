import org.gradle.process.ExecOperations
import javax.inject.Inject

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

val ndk = "28.2.13676358"

/** Builds the Rust library for the phone, and Kotlin bindings from a host build. */
abstract class BuildCore @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val sources: ConfigurableFileCollection

    @get:Internal
    abstract val root: DirectoryProperty

    @get:Internal
    abstract val ndkDir: DirectoryProperty

    @get:Input
    abstract val abis: ListProperty<String>

    @get:OutputDirectory
    abstract val libraries: DirectoryProperty

    @get:OutputDirectory
    abstract val bindings: DirectoryProperty

    @TaskAction
    fun build() {
        val rootDir = root.get().asFile
        fun cargo(vararg arguments: String) = exec.exec {
            workingDir = rootDir
            environment("ANDROID_NDK_HOME", ndkDir.get().asFile.path)
            commandLine("cargo", *arguments)
        }
        val targets = abis.get().flatMap { listOf("-t", it) }.toTypedArray()
        cargo("ndk", *targets, "-P", "29", "-o", libraries.get().asFile.path, "build", "--release", "--locked", "-p", "recto-ffi")
        cargo("build", "--locked", "-p", "recto-ffi")
        cargo(
            "run", "-q", "--locked", "-p", "recto-ffi", "--features", "bindgen", "--bin", "uniffi-bindgen", "--",
            "generate", "target/debug/librecto.so", "--language", "kotlin", "--no-format",
            "--out-dir", bindings.get().asFile.path,
        )
    }
}

val buildCore = tasks.register<BuildCore>("buildCore") {
    val repository = rootDir.parentFile
    root = repository
    ndkDir = androidComponents.sdkComponents.sdkDirectory.map { it.dir("ndk/$ndk") }
    abis = listOf("arm64-v8a", "x86_64")
    sources.from(
        fileTree(repository) {
            include("Cargo.toml", "Cargo.lock", "core/src/**", "core/Cargo.toml", "ffi/**")
        },
    )
}

android {
    namespace = "com.ryuk.recto"
    compileSdk = 37
    ndkVersion = ndk

    defaultConfig {
        // Libraries bring code for processors that the core is not built for.
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
        applicationId = "com.ryuk.recto"
        manifestPlaceholders["label"] = "Recto"
        minSdk = 29
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
        // Release code signed with the debug key, for measuring on a phone.
        create("benchmark") {
            initWith(getByName("release"))
            signingConfig = signingConfigs.getByName("debug")
            // -Pcopy=test installs next to the real one, with its own name and library.
            val copy = providers.gradleProperty("copy").orNull
            if (copy != null) {
                applicationIdSuffix = ".$copy"
                manifestPlaceholders["label"] = "Recto $copy"
            }
            matchingFallbacks += "release"
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    androidResources {
        // Already compressed, in parts that are read in place.
        noCompress += "dict"
    }

    packaging {
        resources.excludes += "/META-INF/{AL2.0,LGPL2.1}"
    }
}

androidComponents {
    onVariants { variant ->
        variant.sources.jniLibs?.addGeneratedSourceDirectory(buildCore, BuildCore::libraries)
        variant.sources.kotlin?.addGeneratedSourceDirectory(buildCore, BuildCore::bindings)
    }
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.animation)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    implementation(libs.compose.ui)
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.viewmodel.compose)
    implementation(libs.core.ktx)
    implementation(libs.coroutines.android)
    implementation(libs.profileinstaller)
    implementation(libs.jna) { artifact { type = "aar" } }
    androidTestImplementation(libs.test.junit)
    androidTestImplementation(libs.test.runner)
    androidTestImplementation(libs.coroutines.test)
}
