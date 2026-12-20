package app.ytforge.bridge;

import android.app.Activity;
import android.app.Application;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;

import java.io.File;
import java.lang.ref.WeakReference;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Thin Java bridge injected into YouTube's {@code Application.onCreate()}.
 * Loads {@code libytforge.so}, syncs device locale, tracks the foreground Activity,
 * installs a localized dynamic App Shortcut, and delegates UI rendering to {@link YtForgeUiRenderer}.
 */
public final class YtForgeBridge {
    public static final String TAG = "YTForge";
    public static final String EXTRA_OPEN_SETTINGS = "app.ytforge.OPEN_SETTINGS";
    public static final String EXTRA_VIDEO_URL = "app.ytforge.VIDEO_URL";
    public static final String ACTION_OPEN_SETTINGS = "app.ytforge.ACTION_OPEN_SETTINGS";
    public static final String ACTION_INSPECT_VIDEO = "app.ytforge.ACTION_INSPECT_VIDEO";

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final ExecutorService WORKER = Executors.newSingleThreadExecutor();
    private static volatile boolean initialized = false;
    private static volatile boolean nativeReady = false;
    private static volatile String effectiveLang = normalizeLang(safeDeviceLang());
    private static volatile WeakReference<Activity> currentActivity = new WeakReference<>(null);

    private YtForgeBridge() {}

    public static void init(final Application app) {
        if (app == null || initialized) return;
        initialized = true;
        Log.i(TAG, "YtForgeBridge.init() called for " + app.getPackageName());

        try {
            SettingsShortcut.install(app);
        } catch (Throwable t) {
            Log.w(TAG, "Shortcut install skipped: " + t.getMessage());
        }

        app.registerActivityLifecycleCallbacks(new Application.ActivityLifecycleCallbacks() {
            @Override
            public void onActivityCreated(Activity activity, Bundle savedInstanceState) {
                maybeHandleOpenIntent(activity, activity.getIntent());
            }

            @Override
            public void onActivityStarted(Activity activity) {}

            @Override
            public void onActivityResumed(Activity activity) {
                currentActivity = new WeakReference<>(activity);
                maybeHandleOpenIntent(activity, activity.getIntent());
                if (nativeReady) {
                    FloatingPillOverlay.sync(activity, YtForgeNative.nativeGetFloatingPillEnabled());
                }
            }

            @Override
            public void onActivityPaused(Activity activity) {
                FloatingPillOverlay.detach(activity);
            }

            @Override
            public void onActivityStopped(Activity activity) {}

            @Override
            public void onActivitySaveInstanceState(Activity activity, Bundle outState) {}

            @Override
            public void onActivityDestroyed(Activity activity) {
                FloatingPillOverlay.detach(activity);
                YtForgeUiRenderer.dismissIfShowingFor(activity);
                Activity cur = currentActivity.get();
                if (cur == activity) {
                    currentActivity = new WeakReference<>(null);
                }
            }
        });

        // Initialize Rust runtime off the main thread to avoid slowing app cold start
        WORKER.execute(() -> {
            if (!YtForgeNative.ensureLoaded()) {
                Log.e(TAG, "Failed to load libytforge.so: " + YtForgeNative.getLoadError());
                return;
            }
            File dataDir = new File(app.getFilesDir(), "ytforge");
            String abi = (Build.SUPPORTED_ABIS != null && Build.SUPPORTED_ABIS.length > 0)
                    ? Build.SUPPORTED_ABIS[0]
                    : "unknown";
            String hostVersion = readHostVersion(app);
            boolean ok = YtForgeNative.nativeInit(dataDir.getAbsolutePath(), abi, hostVersion);
            String deviceLang = safeDeviceLang();
            if (ok) {
                try {
                    YtForgeNative.nativeSetLanguage(deviceLang);
                } catch (Throwable t) {
                    Log.w(TAG, "nativeSetLanguage skipped: " + t.getMessage());
                }
            }
            nativeReady = ok;
            Log.i(TAG, "libytforge.so v" + safeVersion() + " init=" + ok
                    + " abi=" + abi + " host=" + hostVersion + " lang=" + deviceLang);
            if (ok) {
                MAIN.post(() -> {
                    Activity act = currentActivity.get();
                    if (isActivityAlive(act)) {
                        FloatingPillOverlay.sync(act, YtForgeNative.nativeGetFloatingPillEnabled());
                    }
                });
            }
        });
    }

    public static void openSettings() {
        Activity act = currentActivity.get();
        if (isActivityAlive(act)) {
            openSettings(act);
        }
    }

    public static void openSettings(final Activity activity) {
        if (!isActivityAlive(activity)) return;
        MAIN.post(() -> {
            if (isActivityAlive(activity)) {
                YtForgeUiRenderer.show(activity, "settings");
            }
        });
    }

    public static boolean isNativeReady() {
        return nativeReady;
    }

    public static boolean isThai() {
        return "th".equals(effectiveLang);
    }

    public static String getEffectiveLanguage() {
        return effectiveLang;
    }

    public static void setEffectiveLanguage(Application app, String langTag) {
        String normalized = normalizeLang(langTag);
        if (!normalized.equals(effectiveLang)) {
            effectiveLang = normalized;
            if (app != null) {
                try {
                    SettingsShortcut.updateLabel(app, normalized);
                } catch (Throwable t) {
                    Log.w(TAG, "Shortcut label refresh skipped: " + t.getMessage());
                }
            }
        }
    }

    public static boolean isActivityAlive(Activity activity) {
        if (activity == null || activity.isFinishing()) return false;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.JELLY_BEAN_MR1) {
            return !activity.isDestroyed();
        }
        return true;
    }

    public static void runOnWorker(Runnable task) {
        WORKER.execute(task);
    }

    public static void runOnMain(Runnable task) {
        MAIN.post(task);
    }

    public static void syncPillFromNative(boolean enabled) {
        MAIN.post(() -> {
            Activity act = currentActivity.get();
            if (isActivityAlive(act)) {
                FloatingPillOverlay.sync(act, enabled);
            }
        });
    }

    private static void maybeHandleOpenIntent(Activity activity, Intent intent) {
        if (intent == null || !isActivityAlive(activity)) return;
        String action = intent.getAction();
        if (ACTION_INSPECT_VIDEO.equals(action)) {
            String videoUrl = intent.getStringExtra(EXTRA_VIDEO_URL);
            intent.setAction(Intent.ACTION_MAIN);
            intent.removeExtra(EXTRA_VIDEO_URL);
            if (videoUrl != null && !videoUrl.isEmpty()) {
                WORKER.execute(() -> {
                    if (nativeReady) {
                        YtForgeNative.nativeLookupVideo(videoUrl);
                    }
                    MAIN.post(() -> {
                        if (isActivityAlive(activity)) {
                            YtForgeUiRenderer.show(activity, "inspector");
                        }
                    });
                });
                return;
            }
        }
        boolean shouldOpen = ACTION_OPEN_SETTINGS.equals(action)
                || intent.getBooleanExtra(EXTRA_OPEN_SETTINGS, false);
        if (!shouldOpen) return;
        intent.removeExtra(EXTRA_OPEN_SETTINGS);
        if (ACTION_OPEN_SETTINGS.equals(action)) {
            intent.setAction(Intent.ACTION_MAIN);
        }
        MAIN.postDelayed(() -> openSettings(activity), 350L);
    }

    private static String safeDeviceLang() {
        try {
            String lang = Locale.getDefault().getLanguage();
            return (lang == null || lang.isEmpty()) ? "en" : lang;
        } catch (Throwable t) {
            return "en";
        }
    }

    private static String normalizeLang(String langTag) {
        if (langTag != null && langTag.trim().toLowerCase(Locale.US).startsWith("th")) {
            return "th";
        }
        return "en";
    }

    private static String readHostVersion(Application app) {
        try {
            PackageInfo info = app.getPackageManager().getPackageInfo(app.getPackageName(), 0);
            return info != null && info.versionName != null ? info.versionName : "unknown";
        } catch (Throwable t) {
            return "unknown";
        }
    }

    private static String safeVersion() {
        try {
            return YtForgeNative.nativeGetVersion();
        } catch (Throwable t) {
            return "?";
        }
    }
}
