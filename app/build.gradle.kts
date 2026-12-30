import java.util.Properties

plugins {
    id("com.android.application") version "8.13.1"
    id("org.jetbrains.kotlin.android") version "2.3.21"
    id("org.jetbrains.kotlin.plugin.compose") version "2.3.21"
}

android {
    namespace = "com.zakchat.android"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.zakchat.android"
        minSdk = 23
        targetSdk = 36
        versionCode = 10
        versionName = "0.1.8.1"
    }

    val signingFile = file(providers.environmentVariable("ZAKCHAT_KEYSTORE_PROPERTIES")
        .getOrElse("/Volumes/数据盘/开发/ZakChat-signing/keystore.properties"))
    val releaseSigning = if (signingFile.exists()) {
        val props = Properties().apply {
            signingFile.reader(Charsets.UTF_8).use { load(it) }
        }
        fun required(key: String) = requireNotNull(props.getProperty(key)?.takeIf { it.isNotBlank() }) {
            "签名配置缺少字段：$key"
        }
        signingConfigs.create("release") {
            storeFile = signingFile.parentFile.resolve(required("storeFile")).also {
                require(it.isFile) { "找不到 release 签名密钥库" }
            }
            storeType = "JKS"
            storePassword = required("storePassword")
            keyAlias = required("keyAlias")
            keyPassword = required("keyPassword")
        }
    } else null

    buildTypes {
        debug {
            buildConfigField("String", "ZAKCHAT_DEFAULT_API_BASE_URL", "\"http://10.0.2.2:8080\"")
            manifestPlaceholders["allowCleartext"] = true
        }
        release {
            buildConfigField("String", "ZAKCHAT_DEFAULT_API_BASE_URL", "\"https://82.156.99.214\"")
            manifestPlaceholders["allowCleartext"] = false
            signingConfig = releaseSigning
            isMinifyEnabled = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }

    lint {
        abortOnError = false
        checkReleaseBuilds = false
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

dependencies {
    // UI 组件全部来自 mochi-compose 及其同项目模块（0.7.1 本地发布，见 scripts/publish-mochi-local.sh）
    implementation("io.github.feice11:mochi-compose:0.7.1")
    implementation("io.github.feice11:mochi-icons:0.7.1")
    implementation("io.github.feice11:mochi-markdown:0.7.1")
    implementation("io.github.feice11:mochi-ios:0.7.1")

    implementation(platform("androidx.compose:compose-bom:2026.02.00"))
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("org.jetbrains.kotlinx:kotlinx-collections-immutable:0.5.2")
    implementation("androidx.datastore:datastore-preferences:1.1.7")
    // WP-3 G2：进程被杀/后台时的周期增量同步与本地通知（WorkManager 2.11.x 兼容 minSdk 23）
    implementation("androidx.work:work-runtime-ktx:2.11.2")
    // G2 决策：Coil 仅作非 UI 图片加载基础设施（下载 / 解码 / 内存与磁盘缓存为 Bitmap），展示仍走 mochi 内容槽
    implementation("io.coil-kt:coil:2.7.0")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
}
