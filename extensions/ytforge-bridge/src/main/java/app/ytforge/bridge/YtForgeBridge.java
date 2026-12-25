package app.ytforge.bridge;

import android.app.Activity;
import android.app.Application;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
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
    private static final long OPEN_DELAY_MS = 350L;
    private static final long PENDING_TTL_MS = 10_000L;
    private static final Runnable CONSUME_PENDING = YtForgeBridge::consumePendingScreen;
    private static volatile boolean initialized = false;
    private static volatile boolean nativeReady = false;
    private static volatile String pendingScreen = null;
    private static volatile long pendingAtMs = 0L;
    private static volatile String effectiveLang = normalizeLang(safeDeviceLang());
    private static volatile WeakReference<Activity> currentActivity = new WeakReference<>(null);
    private static volatile WeakReference<Activity> resumedActivity = new WeakReference<>(null);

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
                if (activity != null) {
                    maybeHandleOpenIntent(activity, activity.getIntent());
                }
            }

            @Override
            public void onActivityStarted(Activity activity) {}

            @Override
            public void onActivityResumed(Activity activity) {
                if (!isActivityAlive(activity)) return;
                boolean trampoline = isTrampolineActivity(activity);
                if (!trampoline) {
                    currentActivity = new WeakReference<>(activity);
                    resumedActivity = new WeakReference<>(activity);
                }
                maybeHandleOpenIntent(activity, activity.getIntent());
                if (!trampoline) {
                    if (pendingScreen != null) {
                        MAIN.removeCallbacks(CONSUME_PENDING);
                        MAIN.postDelayed(CONSUME_PENDING, OPEN_DELAY_MS);
                    }
                    if (nativeReady) {
                        FloatingPillOverlay.sync(activity, YtForgeNative.nativeGetFloatingPillEnabled());
                    }
                }
            }

            @Override
            public void onActivityPaused(Activity activity) {
                FloatingPillOverlay.detach(activity);
                if (resumedActivity.get() == activity) {
                    resumedActivity = new WeakReference<>(null);
                }
            }

            @Override
            public void onActivityStopped(Activity activity) {}

            @Override
            public void onActivitySaveInstanceState(Activity activity, Bundle outState) {}

            @Override
            public void onActivityDestroyed(Activity activity) {
                FloatingPillOverlay.detach(activity);
                YtForgeUiRenderer.dismissIfShowingFor(activity);
                if (resumedActivity.get() == activity) {
                    resumedActivity = new WeakReference<>(null);
                }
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

    public static void onNewIntent(final Activity activity, final Intent intent) {
        try {
            if (!isActivityAlive(activity)) return;
            if (!isTrampolineActivity(activity)) {
                currentActivity = new WeakReference<>(activity);
            }
            maybeHandleOpenIntent(activity, intent);
        } catch (Throwable t) {
            Log.w(TAG, "onNewIntent skipped: " + t.getMessage());
        }
    }

    public static boolean isActivityAlive(Activity activity) {
        try {
            if (activity == null || activity.isFinishing()) return false;
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.JELLY_BEAN_MR1) {
                return !activity.isDestroyed();
            }
            return true;
        } catch (Throwable t) {
            return false;
        }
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

    public static boolean handleShareDirectIfWarm(final String videoUrl) {
        final Activity act = currentActivity.get();
        if (!isActivityAlive(act) || isTrampolineActivity(act)) {
            return false;
        }
        Log.i(TAG, "handleShareDirectIfWarm queued for " + act.getClass().getSimpleName());
        schedulePendingScreen("inspector");
        WORKER.execute(() -> {
            if (nativeReady) {
                YtForgeNative.nativeLookupVideo(videoUrl);
                // Refresh open inspector dialog cleanly once lookup completes.
                MAIN.post(() -> {
                    Activity cur = currentActivity.get();
                    if (isActivityAlive(cur) && !isTrampolineActivity(cur)) {
                        YtForgeUiRenderer.show(cur, "inspector");
                    }
                });
            }
        });
        return true;
    }

    private static void maybeHandleOpenIntent(Activity activity, Intent intent) {
        try {
            if (intent == null || !isActivityAlive(activity)) return;
            String action = intent.getAction();
            if (ACTION_INSPECT_VIDEO.equals(action)) {
                String videoUrl = intent.getStringExtra(EXTRA_VIDEO_URL);
                intent.setAction(Intent.ACTION_MAIN);
                intent.removeExtra(EXTRA_VIDEO_URL);
                if (videoUrl != null && !videoUrl.isEmpty()) {
                    Log.i(TAG, "ACTION_INSPECT_VIDEO received: " + videoUrl);
                    schedulePendingScreen("inspector");
                    WORKER.execute(() -> {
                        if (nativeReady) {
                            YtForgeNative.nativeLookupVideo(videoUrl);
                            MAIN.post(() -> {
                                Activity cur = resumedActivity.get();
                                if (isActivityAlive(cur) && !isTrampolineActivity(cur)) {
                                    YtForgeUiRenderer.show(cur, "inspector");
                                }
                            });
                        }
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
            schedulePendingScreen("settings");
        } catch (Throwable t) {
            Log.w(TAG, "maybeHandleOpenIntent skipped: " + t.getMessage());
        }
    }

    private static void schedulePendingScreen(String screen) {
        pendingScreen = screen;
        pendingAtMs = SystemClock.elapsedRealtime();
        MAIN.removeCallbacks(CONSUME_PENDING);
        MAIN.postDelayed(CONSUME_PENDING, OPEN_DELAY_MS);
    }

    private static void consumePendingScreen() {
        try {
            String screen = pendingScreen;
            if (screen == null) return;
            if (SystemClock.elapsedRealtime() - pendingAtMs > PENDING_TTL_MS) {
                pendingScreen = null;
                return;
            }
            Activity act = resumedActivity.get();
            if (!isActivityAlive(act) || isTrampolineActivity(act)) {
                return;
            }
            pendingScreen = null;
            Log.i(TAG, "Opening screen: " + screen);
            YtForgeUiRenderer.show(act, screen);
        } catch (Throwable t) {
            Log.w(TAG, "consumePendingScreen skipped: " + t.getMessage());
        }
    }

    private static boolean isTrampolineActivity(Activity activity) {
        if (activity == null) return true;
        String name = activity.getClass().getName();
        return name.contains("Shell$") || name.contains("Shell_");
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
