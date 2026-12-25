package app.ytforge.bridge;

import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.provider.MediaStore;
import android.util.Log;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * Minimal zero-dependency Android shared-storage exporter for files downloaded by Rust.
 * Uses {@link MediaStore.Downloads} on API 29+ (no runtime storage permission needed).
 */
public final class YtForgeStorage {
    private YtForgeStorage() {}

    public static String exportToDownloads(Context context, String sourcePath, String displayName) {
        if (context == null || sourcePath == null || sourcePath.isEmpty()) {
            return null;
        }
        File src = new File(sourcePath);
        if (!src.exists() || !src.isFile()) {
            return null;
        }
        String name = (displayName != null && !displayName.trim().isEmpty())
                ? displayName.trim()
                : src.getName();
        String mime = guessMime(name);

        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                ContentResolver resolver = context.getContentResolver();
                ContentValues values = new ContentValues();
                values.put(MediaStore.Downloads.DISPLAY_NAME, name);
                values.put(MediaStore.Downloads.MIME_TYPE, mime);
                values.put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/YTForge");
                values.put(MediaStore.Downloads.IS_PENDING, 1);

                Uri uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
                if (uri == null) return null;

                try (InputStream in = new FileInputStream(src);
                     OutputStream out = resolver.openOutputStream(uri)) {
                    if (out == null) return null;
                    copy(in, out);
                }
                ContentValues done = new ContentValues();
                done.put(MediaStore.Downloads.IS_PENDING, 0);
                resolver.update(uri, done, null, null);
                return "Download/YTForge/" + name;
            } else {
                File dir = context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS);
                if (dir == null) return null;
                File outDir = new File(dir, "YTForge");
                if (!outDir.exists() && !outDir.mkdirs()) return null;
                File dst = new File(outDir, name);
                try (InputStream in = new FileInputStream(src);
                     OutputStream out = new FileOutputStream(dst)) {
                    copy(in, out);
                }
                return dst.getAbsolutePath();
            }
        } catch (Throwable t) {
            Log.w(YtForgeBridge.TAG, "exportToDownloads failed: " + t.getMessage());
            return null;
        }
    }

    private static void copy(InputStream in, OutputStream out) throws Exception {
        byte[] buf = new byte[16 * 1024];
        int n;
        while ((n = in.read(buf)) >= 0) {
            out.write(buf, 0, n);
        }
        out.flush();
    }

    private static String guessMime(String name) {
        String lower = name.toLowerCase();
        if (lower.endsWith(".mp4")) return "video/mp4";
        if (lower.endsWith(".webm")) return "video/webm";
        if (lower.endsWith(".m4a")) return "audio/mp4";
        if (lower.endsWith(".mp3")) return "audio/mpeg";
        if (lower.endsWith(".m3u8")) return "application/vnd.apple.mpegurl";
        return "application/octet-stream";
    }
}
