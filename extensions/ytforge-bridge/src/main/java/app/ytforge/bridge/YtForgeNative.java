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

    public static native boolean nativeGetFloatingPillEnabled();
}
