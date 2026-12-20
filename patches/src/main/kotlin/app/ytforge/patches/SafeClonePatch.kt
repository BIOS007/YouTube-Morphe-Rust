package app.ytforge.patches

import app.morphe.patcher.patch.document
import app.morphe.patcher.patch.patch
import app.morphe.patcher.patch.stringOption
import org.w3c.dom.Element

@Suppress("unused")
val safeClonePatch = patch(
    name = "YTForge Safe Clone",
    description = "Optional side-by-side clone patch (disabled by default) that renames the package, custom permissions (C2D_MESSAGE / DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION), and provider authorities so YouTube installs alongside the official app.",
    default = false,
) {
    compatibleWith(Constants.COMPATIBILITY_YOUTUBE)

    val clonePackageName by stringOption(
        key = "packageName",
        title = "Cloned package name",
        description = "Target package name for side-by-side installation.",
        default = "com.google.android.youtube.ytforge",
        required = true,
    )

    execute {
        val newPkg = clonePackageName!!.trim()
        document("AndroidManifest.xml").use { manifest ->
            val root = manifest.documentElement
            val oldPkg = root.getAttribute("package")
            if (oldPkg.isBlank() || oldPkg == newPkg) return@use
            root.setAttribute("package", newPkg)

            val allNodes = manifest.getElementsByTagName("*")
            for (i in 0 until allNodes.length) {
                val el = allNodes.item(i) as? Element ?: continue
                val tag = el.tagName

                // Rename package-owned <permission> / <uses-permission> declarations
                if (tag == "permission" || tag == "uses-permission") {
                    val name = el.getAttribute("android:name")
                    if (name.startsWith("$oldPkg.")) {
                        el.setAttribute("android:name", newPkg + name.removePrefix(oldPkg))
                    }
                }

                // Rename provider authorities to prevent INSTALL_FAILED_CONFLICTING_PROVIDER
                if (tag == "provider") {
                    val auth = el.getAttribute("android:authorities")
                    if (auth.isNotBlank()) {
                        val updated = auth.split(';').joinToString(";") { part ->
                            val trimmed = part.trim()
                            when {
                                trimmed == oldPkg -> newPkg
                                trimmed.startsWith("$oldPkg.") -> newPkg + trimmed.removePrefix(oldPkg)
                                trimmed.startsWith("com.google.android.youtube") -> trimmed.replaceFirst("com.google.android.youtube", newPkg)
                                else -> trimmed
                            }
                        }
                        el.setAttribute("android:authorities", updated)
                    }
                }

                // Keep internal component class names fully qualified after package rename
                if (tag == "activity" || tag == "activity-alias" || tag == "service" || tag == "receiver" || tag == "provider" || tag == "application") {
                    val name = el.getAttribute("android:name")
                    if (name.startsWith(".")) {
                        el.setAttribute("android:name", oldPkg + name)
                    }
                    if (tag == "activity-alias") {
                        val target = el.getAttribute("android:targetActivity")
                        if (target.startsWith(".")) {
                            el.setAttribute("android:targetActivity", oldPkg + target)
                        }
                    }
                }
            }
        }
    }
}
