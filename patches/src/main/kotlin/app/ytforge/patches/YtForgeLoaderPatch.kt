package app.ytforge.patches

import app.morphe.patcher.extensions.InstructionExtensions.addInstruction
import app.morphe.patcher.patch.PatchException
import app.morphe.patcher.patch.classDefByOrNull
import app.morphe.patcher.patch.document
import app.morphe.patcher.patch.listApkEntries
import app.morphe.patcher.patch.mutableClassDefBy
import app.morphe.patcher.patch.patch
import app.morphe.patcher.patch.resourceFile
import org.w3c.dom.Element

private const val BRIDGE_CLASS = "Lapp/ytforge/bridge/YtForgeBridge;"
private const val LIB_NAME = "libytforge.so"

private val LOADER_RESOURCES = mapOf(
    "arm64-v8a" to "/ytforge/lib/arm64-v8a/$LIB_NAME",
    "x86_64" to "/ytforge/lib/x86_64/$LIB_NAME",
)

@Suppress("unused")
val ytForgeLoaderPatch = patch(
    name = "YTForge Rust Loader",
    description = "Injects libytforge.so (arm64-v8a + x86_64), QuickJS plugin runtime, DeArrow, RYD, SponsorBlock, SQLite cache, and Rust-driven settings UI. Safe to pair with MorpheApp/morphe-patches.",
    default = true,
) {
    compatibleWith(
        Constants.COMPATIBILITY_YOUTUBE,
        Constants.COMPATIBILITY_YOUTUBE_MORPHE,
    )

    extendWith("extensions/ytforge-bridge.mpe")

    execute {
        // 1. Read Application class name from AndroidManifest.xml and enforce extractNativeLibs="true"
        //    so newly added libytforge.so binaries load cleanly regardless of zip alignment.
        val appClassName = document("AndroidManifest.xml").use { manifest ->
            val appEl = manifest.getElementsByTagName("application").item(0) as? Element
                ?: throw PatchException("Missing <application> tag in AndroidManifest.xml")
            appEl.setAttribute("android:extractNativeLibs", "true")
            appEl.getAttribute("android:name").takeIf { it.isNotBlank() }
                ?: throw PatchException("Missing android:name on <application> in AndroidManifest.xml")
        }

        val normalizedAppClass = if (appClassName.startsWith(".")) {
            "com.google.android.youtube$appClassName"
        } else {
            appClassName
        }

        // 2. Embed libytforge.so for every supported ABI present in the target APK.
        val libEntries = listApkEntries("lib/")
        val targetAbis = libEntries
            .mapNotNull { it.removePrefix("lib/").substringBefore('/').takeIf(String::isNotEmpty) }
            .distinct()
            .filter { it in LOADER_RESOURCES }

        if (targetAbis.isEmpty()) {
            throw PatchException(
                "No supported ABI (${LOADER_RESOURCES.keys.joinToString()}) found in APK lib/ directory."
            )
        }

        for (abi in targetAbis) {
            val resPath = LOADER_RESOURCES.getValue(abi)
            // Anonymous object resolves the patch bundle's own class loader where .so resources live.
            val loaderBytes = object {}.javaClass.getResourceAsStream(resPath)?.readBytes()
                ?: throw PatchException("Missing embedded loader resource $resPath in .mpp bundle.")
            resourceFile("lib/$abi/$LIB_NAME", copy = false).writeBytes(loaderBytes)
        }

        // 3. Walk the Application inheritance chain until we find onCreate()V (before android.app.Application).
        var currentType = "L${normalizedAppClass.replace('.', '/')};"
        var injected = false
        var hops = 0

        while (hops < 8 && currentType != "Landroid/app/Application;" && currentType != "Ljava/lang/Object;") {
            val classDef = classDefByOrNull(currentType) ?: break
            val onCreate = classDef.methods.firstOrNull {
                it.name == "onCreate" && it.parameterTypes.isEmpty() && it.returnType == "V"
            }
            if (onCreate != null) {
                val mutableClass = mutableClassDefBy(currentType)
                val mutableOnCreate = mutableClass.methods.first {
                    it.name == "onCreate" && it.parameterTypes.isEmpty() && it.returnType == "V"
                }
                // Insert right after invoke-super onCreate() (index 1) if present, else at index 0.
                val impl = mutableOnCreate.implementation
                    ?: throw PatchException("onCreate() in $currentType has no bytecode implementation.")
                val insertIndex = impl.instructions.indexOfFirst { ins ->
                    val s = ins.opcode.name
                    s.startsWith("INVOKE_SUPER")
                }.let { idx -> if (idx >= 0) idx + 1 else 0 }

                mutableOnCreate.addInstruction(
                    insertIndex,
                    "invoke-static {p0}, $BRIDGE_CLASS->init(Landroid/app/Application;)V"
                )
                injected = true
                break
            }
            currentType = classDef.superclass ?: break
            hops++
        }

        if (!injected) {
            throw PatchException(
                "Could not locate Application.onCreate()V starting from $normalizedAppClass."
            )
        }

        // 4. Best-effort YouTube Settings menu entry (zero R8 fingerprints; falls back silently to
        //    App Shortcut + optional Floating Pill if a future YouTube version removes this XML).
        //    Note: Runs inside execute/finalize after any package-rename patch resolves final package.
    }

    finalize {
        runCatching {
            val (pkgName, launcherClass) = document("AndroidManifest.xml").use { m ->
                val pkg = m.documentElement.getAttribute("package")
                var launcher: String? = null
                val aliases = m.getElementsByTagName("activity-alias")
                for (i in 0 until aliases.length) {
                    val el = aliases.item(i) as? Element ?: continue
                    val filters = el.getElementsByTagName("action")
                    for (j in 0 until filters.length) {
                        val a = filters.item(j) as? Element ?: continue
                        if (a.getAttribute("android:name") == "android.intent.action.MAIN") {
                            launcher = el.getAttribute("android:name")
                            break
                        }
                    }
                    if (launcher != null) break
                }
                pkg to launcher
            }
            if (pkgName.isNullOrBlank()) return@runCatching
            document("res/xml/settings_fragment_cairo.xml").use { d ->
                val screen = d.documentElement ?: return@use
                val pref = d.createElement("Preference")
                pref.setAttribute("android:key", "ytforge_settings")
                pref.setAttribute("android:title", "YTForge Settings & Plugins")
                pref.setAttribute(
                    "android:summary",
                    "Rust runtime, QuickJS plugins, DeArrow, RYD, SponsorBlock"
                )
                val intent = d.createElement("intent")
                intent.setAttribute("android:action", "app.ytforge.ACTION_OPEN_SETTINGS")
                intent.setAttribute("android:targetPackage", pkgName)
                if (!launcherClass.isNullOrBlank()) {
                    val fqcn = if (launcherClass.startsWith(".")) "$pkgName$launcherClass" else launcherClass
                    intent.setAttribute("android:targetClass", fqcn)
                }
                pref.appendChild(intent)
                val firstChild = screen.firstChild
                if (firstChild != null) screen.insertBefore(pref, firstChild) else screen.appendChild(pref)
            }
        }
    }
}
