pluginManagement {
    repositories {
        mavenLocal()
        google()
        maven(url = "https://maven.aliyun.com/repository/gradle-plugin")
        maven(url = "https://maven.aliyun.com/repository/public")
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        // mochi-compose 0.7.1 由 scripts/publish-mochi-local.sh 从上游源码发布到本地 Maven 仓库
        mavenLocal()
        google()
        maven(url = "https://maven.aliyun.com/repository/public")
        maven(url = "https://maven-central.storage-download.googleapis.com/maven2/")
        mavenCentral()
    }
}

rootProject.name = "ZakChat"
