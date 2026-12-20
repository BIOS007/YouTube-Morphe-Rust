package app.ytforge.patches

import app.morphe.patcher.patch.ApkFileType
import app.morphe.patcher.patch.AppTarget
import app.morphe.patcher.patch.Compatibility

object Constants {
    val COMPATIBILITY_YOUTUBE = Compatibility(
        name = "YouTube",
        packageName = "com.google.android.youtube",
        apkFileType = ApkFileType.APK,
        appIconColor = 0xFF0000,
        targets = listOf(
            // Flexible wildcard target so the thin Application.onCreate loader survives YouTube updates
            AppTarget(version = null, isExperimental = true),
            AppTarget(version = "21.51.370"),
            AppTarget(version = "21.35.448"),
        ),
    )

    val COMPATIBILITY_YOUTUBE_MORPHE = Compatibility(
        name = "YouTube Morphe",
        packageName = "app.morphe.android.youtube",
        apkFileType = ApkFileType.APK,
        appIconColor = 0x1E88E5,
        targets = listOf(
            AppTarget(version = null, isExperimental = true),
            AppTarget(version = "21.35.448"),
        ),
    )
}
