# R8 rules shared by all extensions (applied in settings.gradle.kts).

-dontobfuscate
-dontoptimize
-keepattributes *

-keep class app.ytforge.bridge.** { *; }
-keep class !kotlin.**,!kotlinx.**,** {
    *;
}
