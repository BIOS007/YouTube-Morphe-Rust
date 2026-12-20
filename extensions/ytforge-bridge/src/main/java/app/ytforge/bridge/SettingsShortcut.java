package app.ytforge.bridge;

import android.app.Application;
import android.content.Intent;
import android.content.pm.ShortcutInfo;
import android.content.pm.ShortcutManager;
import android.graphics.drawable.Icon;
import android.os.Build;

import java.util.Collections;
import java.util.Locale;

/**
 * Adds a dynamic App Shortcut ("YTForge" / "ตั้งค่า YTForge") that works even when YouTube's
 * internal Settings menu fingerprints change across app versions.
 */
public final class SettingsShortcut {
    private static final String SHORTCUT_ID = "ytforge_settings";

    private SettingsShortcut() {}

    public static void install(Application app) {
        updateLabel(app, safeDeviceLang());
    }

    public static void updateLabel(Application app, String langTag) {
        if (app == null || Build.VERSION.SDK_INT < Build.VERSION_CODES.N_MR1) return;
        ShortcutManager sm = app.getSystemService(ShortcutManager.class);
        if (sm == null) return;

        Intent launch = app.getPackageManager().getLaunchIntentForPackage(app.getPackageName());
        if (launch == null) return;
        launch.setAction(YtForgeBridge.ACTION_OPEN_SETTINGS);
        launch.putExtra(YtForgeBridge.EXTRA_OPEN_SETTINGS, true);
        launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK
                | Intent.FLAG_ACTIVITY_CLEAR_TOP
                | Intent.FLAG_ACTIVITY_SINGLE_TOP);

        boolean th = langTag != null && langTag.trim().toLowerCase(Locale.US).startsWith("th");
        String longLabel = th ? "ตั้งค่า YTForge" : "YTForge Settings";

        ShortcutInfo info = new ShortcutInfo.Builder(app, SHORTCUT_ID)
                .setShortLabel("YTForge")
                .setLongLabel(longLabel)
                .setIcon(Icon.createWithResource(app, android.R.drawable.ic_menu_manage))
                .setIntent(launch)
                .build();

        sm.addDynamicShortcuts(Collections.singletonList(info));
    }

    private static String safeDeviceLang() {
        try {
            String lang = Locale.getDefault().getLanguage();
            return lang != null ? lang : "en";
        } catch (Throwable t) {
            return "en";
        }
    }
}
