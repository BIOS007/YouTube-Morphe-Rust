package app.ytforge.bridge;

/**
 * JNI bridge declarations implemented by {@code libytforge.so} ({@code crates/ytforge-loader}).
 */
public final class YtForgeNative {
    private static volatile boolean loaded = false;
    private static volatile String loadError = null;

    private YtForgeNative() {}

    public static boolean ensureLoaded() {
        if (loaded) return true;
        synchronized (YtForgeNative.class) {
            if (loaded) return true;
            try {
                System.loadLibrary("ytforge");
                loaded = true;
                loadError = null;
                return true;
            } catch (Throwable t) {
                loadError = t.getClass().getSimpleName() + ": " + t.getMessage();
                return false;
            }
        }
    }

    public static boolean isLoaded() {
        return loaded;
    }

    public static String getLoadError() {
        return loadError;
    }

    public static native String nativeGetVersion();

    public static native boolean nativeInit(String dataDir, String abi, String hostVersion);

    public static native void nativeSetLanguage(String langTag);

    public static native String nativeGetUi(String screenId);

    public static native String nativeInvoke(String screenId, String actionId, String value);

    public static native String nativeLookupVideo(String videoIdOrUrl);

    /**
     * Coarse-grained batched enrichment entrypoint: accepts a JSON array of video IDs/URLs
     * (or comma/newline-separated list) and returns a compact serialized JSON batch payload
     * backed by Rust's pooled async HTTP client, SQLite TTL cache, and active plugin hooks.
     */
    public static native String nativeLookupVideosBatch(String videoIdsJson);

    public static String lookupVideosBatchSafe(String videoIdsJson) {
        if (!loaded || videoIdsJson == null || videoIdsJson.isEmpty()) {
            return "{\"items\":[],\"deduplicated_count\":0,\"cache_hit_videos\":0,\"errors\":[]}";
        }
        try {
            String out = nativeLookupVideosBatch(videoIdsJson);
            return out != null ? out : "{\"items\":[],\"deduplicated_count\":0,\"cache_hit_videos\":0,\"errors\":[]}";
        } catch (Throwable t) {
            return "{\"items\":[],\"deduplicated_count\":0,\"cache_hit_videos\":0,\"errors\":[]}";
        }
    }

    /**
     * Searches local SQLite FTS5 video history and transcript cache.
     * Fails open with an empty result envelope if native library is unavailable.
     */
    public static native String nativeSearchIndex(String query, int limit);

    public static String searchIndexSafe(String query, int limit) {
        if (!loaded) {
            return "{\"hits\":[],\"fts_enabled\":false,\"indexed_videos\":0}";
        }
        try {
            String out = nativeSearchIndex(query != null ? query : "", limit > 0 ? limit : 15);
            return out != null ? out : "{\"hits\":[],\"fts_enabled\":false,\"indexed_videos\":0}";
        } catch (Throwable t) {
            return "{\"hits\":[],\"fts_enabled\":false,\"indexed_videos\":0}";
        }
    }

    /**
     * Upserts a JSON-encoded {@code VideoIndexEntry} (video_id, original_title, dearrow_title,
     * channel, transcript) into the local SQLite FTS5 index.
     */
    public static native boolean nativeIndexVideoMetadata(String entryJson);

    public static boolean indexVideoMetadataSafe(String entryJson) {
        if (!loaded || entryJson == null || entryJson.isEmpty()) {
            return false;
        }
        try {
            return nativeIndexVideoMetadata(entryJson);
        } catch (Throwable t) {
            return false;
        }
    }

    /**
     * Inspects direct MP4/WebM/HLS URLs, public YouTube URLs (oEmbed), or optional player JSON.
     */
    public static native String nativeInspectStreams(String input, String optionalPlayerJson);

    public static String inspectStreamsSafe(String input, String optionalPlayerJson) {
        if (!loaded || input == null || input.isEmpty()) {
            return "{\"streams\":[],\"warnings\":[]}";
        }
        try {
            String out = nativeInspectStreams(input, optionalPlayerJson != null ? optionalPlayerJson : "");
            return out != null ? out : "{\"streams\":[],\"warnings\":[]}";
        } catch (Throwable t) {
            return "{\"streams\":[],\"warnings\":[]}";
        }
    }

    /**
     * Starts an async multi-connection Range download inside Rust and returns initial progress JSON.
     */
    public static native String nativeDownloadStream(String url, String fileName, int connections);

    public static String downloadStreamSafe(String url, String fileName, int connections) {
        if (!loaded || url == null || url.isEmpty()) {
            return "{\"state\":\"failed\",\"error\":\"native unavailable\"}";
        }
        try {
            String out = nativeDownloadStream(url, fileName != null ? fileName : "", connections > 0 ? connections : 4);
            return out != null ? out : "{\"state\":\"failed\",\"error\":\"null response\"}";
        } catch (Throwable t) {
            return "{\"state\":\"failed\",\"error\":\"bridge error\"}";
        }
    }

    public static native String nativeGetDownloadStatus();

    public static String getDownloadStatusSafe() {
        if (!loaded) {
            return "{\"state\":\"idle\"}";
        }
        try {
            String out = nativeGetDownloadStatus();
            return out != null ? out : "{\"state\":\"idle\"}";
        } catch (Throwable t) {
            return "{\"state\":\"idle\"}";
        }
    }

    public static native boolean nativeCancelDownload();

    public static boolean cancelDownloadSafe() {
        if (!loaded) return false;
        try {
            return nativeCancelDownload();
        } catch (Throwable t) {
            return false;
        }
    }

    public static native boolean nativeGetFloatingPillEnabled();

    /**
     * Returns serialized {@code PerfSnapshot} JSON (cache WAL/page/bytes, fetcher pool metrics, proxy stats).
     */
    public static native String nativeGetPerfStats();

    public static String getPerfStatsSafe() {
        if (!loaded) {
            return "{\"error\":\"native unavailable\"}";
        }
        try {
            String out = nativeGetPerfStats();
            return out != null ? out : "{\"error\":\"null response\"}";
        } catch (Throwable t) {
            return "{\"error\":\"bridge error\"}";
        }
    }

    /**
     * Starts or stops the opt-in localhost-only Loopback Filter Proxy ({@code 127.0.0.1}) and returns {@code ProxyStats} JSON.
     */
    public static native String nativeSetLoopbackProxy(boolean enabled);

    public static String setLoopbackProxySafe(boolean enabled) {
        if (!loaded) {
            return "{\"running\":false,\"last_error\":\"native unavailable\"}";
        }
        try {
            String out = nativeSetLoopbackProxy(enabled);
            return out != null ? out : "{\"running\":false,\"last_error\":\"null response\"}";
        } catch (Throwable t) {
            return "{\"running\":false,\"last_error\":\"bridge error\"}";
        }
    }
}
