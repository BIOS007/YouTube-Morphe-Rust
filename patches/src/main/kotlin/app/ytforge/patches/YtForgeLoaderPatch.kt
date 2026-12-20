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
private const val MAIN_ACTIVITY_CLASS = "Lcom/google/android/apps/youtube/app/watchwhile/MainActivity;"
private const val LIB_NAME = "libytforge.so"
private const val ACC_STATIC = 0x8
private const val ACC_NATIVE = 0x100
private const val ACC_ABSTRACT = 0x400

private val LOADER_RESOURCES = mapOf(
    "arm64-v8a" to "/ytforge/lib/arm64-v8a/$LIB_NAME",
    "x86_64" to "/ytforge/lib/x86_64/$LIB_NAME",
)

@Suppress("unused")
val ytForgeLoaderPatch = patch(
    name = "YTForge Rust Loader",
    description = "Injects libytforge.so (arm64-v8a + x86_64), QuickJS/wasmi plugins, DeArrow, RYD, SponsorBlock, SQLite cache, and Share-sheet YTForge Inspect. Target app.morphe.android.youtube ONLY (requires MorpheApp/morphe-patches GmsCore support — do not patch stock com.google.android.youtube alone).",
    default = true,
) {
    compatibleWith(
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

        // 4. Best-effort warm-intent hook on MainActivity.onNewIntent(Intent) (walks superclasses
        //    such as SwipeControlsHostActivity -> Lrbc; -> Lrda; on 21.35.448 or Lsnr; -> Lsqg;
        //    on 21.51.370). Wrapped gracefully so future YouTube refactors never abort patching.
        runCatching {
            val startActivityClass = if (classDefByOrNull(MAIN_ACTIVITY_CLASS) != null) {
                MAIN_ACTIVITY_CLASS
            } else {
                val manifestTarget = runCatching {
                    document("AndroidManifest.xml").use { m ->
                        val info = resolveActiveLauncher(m)
                        val raw = info.targetActivity ?: info.componentName
                        raw?.takeIf { it.isNotBlank() }?.let { cls ->
                            val fqcn = if (cls.startsWith(".")) "${info.packageName}$cls" else cls
                            "L${fqcn.replace('.', '/')};"
                        }
                    }
                }.getOrNull()
                manifestTarget ?: MAIN_ACTIVITY_CLASS
            }

            var actType = startActivityClass
            var actHops = 0
            while (actHops < 16 && actType != "Landroid/app/Activity;" && actType != "Ljava/lang/Object;") {
                val classDef = classDefByOrNull(actType) ?: break
                val match = classDef.methods.firstOrNull { method ->
                    method.name == "onNewIntent" &&
                        method.parameterTypes.size == 1 &&
                        method.parameterTypes[0].toString() == "Landroid/content/Intent;" &&
                        method.returnType == "V" &&
                        (method.accessFlags and ACC_STATIC) == 0 &&
                        (method.accessFlags and (ACC_NATIVE or ACC_ABSTRACT)) == 0
                }
                if (match != null) {
                    val mutableClass = mutableClassDefBy(actType)
                    val mutableOnNewIntent = mutableClass.methods.firstOrNull { method ->
                        method.name == "onNewIntent" &&
                            method.parameterTypes.size == 1 &&
                            method.parameterTypes[0].toString() == "Landroid/content/Intent;" &&
                            method.returnType == "V" &&
                            (method.accessFlags and ACC_STATIC) == 0 &&
                            (method.accessFlags and (ACC_NATIVE or ACC_ABSTRACT)) == 0
                    }
                    val impl = mutableOnNewIntent?.implementation
                    if (mutableOnNewIntent != null && impl != null && impl.registerCount >= 2) {
                        val invokeOp = if (impl.registerCount <= 16) {
                            "invoke-static {p0, p1}"
                        } else {
                            "invoke-static/range {p0 .. p1}"
                        }
                        mutableOnNewIntent.addInstruction(
                            0,
                            "$invokeOp, $BRIDGE_CLASS->onNewIntent(Landroid/app/Activity;Landroid/content/Intent;)V"
                        )
                    }
                    break
                }
                actType = classDef.superclass ?: break
                actHops++
            }
        }

        // 5. Best-effort YouTube Settings menu entry (zero R8 fingerprints; falls back silently to
        //    App Shortcut + optional Floating Pill if a future YouTube version removes this XML).
        //    Runs inside finalize {} after any package-rename or icon-alias patch resolves final manifest.
    }

    finalize {
        val finalPkg = document("AndroidManifest.xml").use { m ->
            m.documentElement?.getAttribute("package").orEmpty()
        }
        if (finalPkg == "com.google.android.youtube") {
            throw PatchException(
                "YTForge refuses to patch standalone com.google.android.youtube without GmsCore support (causes FATAL EXCEPTION: DG / PackageVerificationRslt: not allowed). Patch app.morphe.android.youtube or pair with MorpheApp/morphe-patches first."
            )
        }
        runCatching {
            val launcher = document("AndroidManifest.xml").use { m ->
                // Register idempotent Share-sheet target ("YTForge Inspect") for zero-fingerprint video lookups.
                val appEl = m.getElementsByTagName("application").item(0) as? Element
                if (appEl != null) {
                    var hasShare = false
                    val acts = appEl.getElementsByTagName("activity")
                    for (i in 0 until acts.length) {
                        val el = acts.item(i) as? Element ?: continue
                        if (el.getAttribute("android:name") == "app.ytforge.bridge.YtForgeShareActivity") {
                            hasShare = true
                            break
                        }
                    }
                    if (!hasShare) {
                        val shareAct = m.createElement("activity")
                        shareAct.setAttribute("android:name", "app.ytforge.bridge.YtForgeShareActivity")
                        shareAct.setAttribute("android:label", "YTForge Inspect")
                        shareAct.setAttribute("android:exported", "true")
                        shareAct.setAttribute("android:excludeFromRecents", "true")
                        shareAct.setAttribute("android:noHistory", "true")
                        shareAct.setAttribute("android:theme", "@android:style/Theme.Translucent.NoTitleBar")
                        val filter = m.createElement("intent-filter")
                        val action = m.createElement("action")
                        action.setAttribute("android:name", "android.intent.action.SEND")
                        val cat = m.createElement("category")
                        cat.setAttribute("android:name", "android.intent.category.DEFAULT")
                        val data = m.createElement("data")
                        data.setAttribute("android:mimeType", "text/plain")
                        filter.appendChild(action)
                        filter.appendChild(cat)
                        filter.appendChild(data)
                        shareAct.appendChild(filter)
                        appEl.appendChild(shareAct)
                    }
                }
                resolveActiveLauncher(m)
            }
            val pkgName = launcher.packageName
            val launcherClass = launcher.componentName
            if (pkgName.isBlank()) return@runCatching
            document("res/xml/settings_fragment_cairo.xml").use { d ->
                val screen = d.documentElement ?: return@use

                // Update in place if already injected (e.g. re-patching), else insert at top.
                var existingPref: Element? = null
                val prefs = screen.getElementsByTagName("Preference")
                for (i in 0 until prefs.length) {
                    val el = prefs.item(i) as? Element ?: continue
                    if (el.getAttribute("android:key") == "ytforge_settings") {
                        existingPref = el
                        break
                    }
                }

                val pref = existingPref ?: d.createElement("Preference")
                pref.setAttribute("android:key", "ytforge_settings")
                pref.setAttribute("android:title", "YTForge")
                pref.setAttribute(
                    "android:summary",
                    "ชื่อคลิป ยอด Dislike & สปอนเซอร์ · Cleaner titles, Dislikes & Sponsors"
                )

                val existingIntent = pref.getElementsByTagName("intent").item(0) as? Element
                val intent = existingIntent ?: d.createElement("intent")
                intent.setAttribute("android:action", "app.ytforge.ACTION_OPEN_SETTINGS")
                intent.setAttribute("android:targetPackage", pkgName)
                if (!launcherClass.isNullOrBlank()) {
                    val fqcn = if (launcherClass.startsWith(".")) "$pkgName$launcherClass" else launcherClass
                    intent.setAttribute("android:targetClass", fqcn)
                } else {
                    intent.removeAttribute("android:targetClass")
                }
                if (existingIntent == null) pref.appendChild(intent)

                if (existingPref == null) {
                    val firstChild = screen.firstChild
                    if (firstChild != null) screen.insertBefore(pref, firstChild) else screen.appendChild(pref)
                }
            }
        }
    }
}

private data class LauncherTarget(
    val packageName: String,
    val componentName: String?,
    val targetActivity: String?,
)

private fun resolveActiveLauncher(manifest: org.w3c.dom.Document): LauncherTarget {
    val pkg = manifest.documentElement?.getAttribute("package").orEmpty()

    fun isExplicitlyEnabled(el: Element): Boolean {
        val enabled = el.getAttribute("android:enabled")
        return enabled.isBlank() || enabled.equals("true", ignoreCase = true)
    }

    fun isNotExplicitlyDisabled(el: Element): Boolean {
        val enabled = el.getAttribute("android:enabled")
        return !enabled.equals("false", ignoreCase = true)
    }

    fun hasMainFilter(el: Element, requireLauncher: Boolean): Boolean {
        val filters = el.getElementsByTagName("intent-filter")
        for (i in 0 until filters.length) {
            val filter = filters.item(i) as? Element ?: continue
            var hasMain = false
            var hasLauncher = !requireLauncher
            val actions = filter.getElementsByTagName("action")
            for (j in 0 until actions.length) {
                val a = actions.item(j) as? Element ?: continue
                if (a.getAttribute("android:name") == "android.intent.action.MAIN") {
                    hasMain = true
                    break
                }
            }
            if (requireLauncher) {
                val categories = filter.getElementsByTagName("category")
                for (j in 0 until categories.length) {
                    val c = categories.item(j) as? Element ?: continue
                    if (c.getAttribute("android:name") == "android.intent.category.LAUNCHER") {
                        hasLauncher = true
                        break
                    }
                }
            }
            if (hasMain && hasLauncher) return true
        }
        return false
    }

    fun findMatch(tag: String, requireLauncher: Boolean, predicate: (Element) -> Boolean): Element? {
        val nodes = manifest.getElementsByTagName(tag)
        for (i in 0 until nodes.length) {
            val el = nodes.item(i) as? Element ?: continue
            val name = el.getAttribute("android:name")
            if (name.isBlank()) continue
            if (predicate(el) && hasMainFilter(el, requireLauncher)) return el
        }
        return null
    }

    val chosen = findMatch("activity-alias", requireLauncher = true, ::isExplicitlyEnabled)
        ?: findMatch("activity-alias", requireLauncher = true, ::isNotExplicitlyDisabled)
        ?: findMatch("activity", requireLauncher = true, ::isExplicitlyEnabled)
        ?: findMatch("activity", requireLauncher = true, ::isNotExplicitlyDisabled)
        ?: findMatch("activity-alias", requireLauncher = false, ::isExplicitlyEnabled)
        ?: findMatch("activity-alias", requireLauncher = false, ::isNotExplicitlyDisabled)
        ?: findMatch("activity", requireLauncher = false, ::isExplicitlyEnabled)
        ?: findMatch("activity", requireLauncher = false, ::isNotExplicitlyDisabled)

    val compName = chosen?.getAttribute("android:name")?.takeIf { it.isNotBlank() }
    val targetAct = chosen?.getAttribute("android:targetActivity")?.takeIf { it.isNotBlank() }
    return LauncherTarget(pkg, compName, targetAct)
}
