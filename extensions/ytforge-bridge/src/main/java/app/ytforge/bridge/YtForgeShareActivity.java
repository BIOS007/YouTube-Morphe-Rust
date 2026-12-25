package app.ytforge.bridge;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.util.Log;

/**
 * Lightweight Share-sheet receiver ("YTForge Inspect").
 * Forwards shared YouTube video links/IDs directly into YTForge Inspector when warm,
 * or via ACTION_INSPECT_VIDEO on the launcher activity when cold.
 */
public final class YtForgeShareActivity extends Activity {
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        try {
            Intent incoming = getIntent();
            String shared = (incoming != null) ? incoming.getStringExtra(Intent.EXTRA_TEXT) : null;
            if (shared != null && !shared.trim().isEmpty()) {
                String trimmed = shared.trim();
                Log.i(YtForgeBridge.TAG, "YtForgeShareActivity received: " + trimmed);
                // If MainActivity is already alive in this process, open Inspector directly
                // (avoids launcher alias trampoline drops on Morphe Custom branding aliases).
                if (YtForgeBridge.handleShareDirectIfWarm(trimmed)) {
                    Log.i(YtForgeBridge.TAG, "YtForgeShareActivity dispatched warm directly");
                } else {
                    Intent launch = getPackageManager().getLaunchIntentForPackage(getPackageName());
                    if (launch != null) {
                        launch.setAction(YtForgeBridge.ACTION_INSPECT_VIDEO);
                        launch.putExtra(YtForgeBridge.EXTRA_VIDEO_URL, trimmed);
                        launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK
                                | Intent.FLAG_ACTIVITY_CLEAR_TOP
                                | Intent.FLAG_ACTIVITY_SINGLE_TOP);
                        startActivity(launch);
                    }
                }
            }
        } catch (Throwable t) {
            Log.w(YtForgeBridge.TAG, "YtForgeShareActivity skipped: " + t.getMessage());
        } finally {
            finish();
        }
    }
}
