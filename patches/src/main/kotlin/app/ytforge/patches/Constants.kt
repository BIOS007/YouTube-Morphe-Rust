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
            // Matches MorpheApp/morphe-patches v2.7.0 recommended + experimental YouTube targets
            AppTarget(version = "21.35.448"),
            AppTarget(version = "21.50.524", isExperimental = true),
            AppTarget(version = "21.49.128", isExperimental = true),
            AppTarget(version = "21.47.485", isExperimental = true),
            AppTarget(version = "21.51.370", isExperimental = true),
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
