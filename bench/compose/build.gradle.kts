// Compose benchmark: the bench answers streamed into AnswerView offscreen on
// the JVM (desktop Compose, Skia), timing every chunk, plus screenshots.
//   cd sdk/android && ./gradlew :bench:run --args="../../bench/raw/nemotron-v03 ../../bench/compose/out"
plugins {
    kotlin("jvm")
    kotlin("plugin.compose")
    id("org.jetbrains.compose")
    application
}

kotlin { jvmToolchain(21) }

dependencies {
    implementation(project(":ui"))
    implementation(compose.desktop.currentOs)
}

application {
    mainClass.set("BenchKt")
    applicationDefaultJvmArgs = listOf(
        "-Djava.library.path=" + rootDir.resolve("../../rust/target.nosync/release").canonicalPath,
        "-Djava.awt.headless=true",
        "-Xmx2g",
    )
}

tasks.named<JavaExec>("run") { workingDir = projectDir }
