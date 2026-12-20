package app.ytforge.bridge;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.util.Log;

/**
 * Lightweight Share-sheet receiver ("YTForge Inspect").
 * Forwards shared YouTube video links/IDs into YTForge Inspector via ACTION_INSPECT_VIDEO
 * without touching YouTube's obfuscated player/feed UI classes.
 */
public final class YtForgeShareActivity extends Activity {
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        try {
            Intent incoming = getIntent();
            String shared = (incoming != null) ? incoming.getStringExtra(Intent.EXTRA_TEXT) : null;
            if (shared != null && !shared.trim().isEmpty()) {
                Intent launch = getPackageManager().getLaunchIntentForPackage(getPackageName());
                if (launch != null) {
                    launch.setAction(YtForgeBridge.ACTION_INSPECT_VIDEO);
                    launch.putExtra(YtForgeBridge.EXTRA_VIDEO_URL, shared.trim());
                    launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK
                            | Intent.FLAG_ACTIVITY_CLEAR_TOP
                            | Intent.FLAG_ACTIVITY_SINGLE_TOP);
                    startActivity(launch);
                }
            }
        } catch (Throwable t) {
            Log.w(YtForgeBridge.TAG, "YtForgeShareActivity skipped: " + t.getMessage());
        } finally {
            finish();
        }
    }
}
