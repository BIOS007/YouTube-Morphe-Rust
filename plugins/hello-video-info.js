// @id hello-video-info
// @name Hello Video Info
// @version 0.1.0
// @description Counts inspected videos and summarizes RYD/SponsorBlock hits
// @permissions player_read, storage, ui_toast

globalThis.ytforgePlugin = {
    onInit() {
        ytforge.log("hello-video-info initialized");
        return "ready";
    },
    onVideoLookup(ctxJson) {
        const ctx = JSON.parse(ctxJson);
        const count = Number(ytforge.storageGet("inspected_count") || "0") + 1;
        ytforge.storageSet("inspected_count", String(count));
        const likes = ctx.ryd && ctx.ryd.likes != null ? ctx.ryd.likes : "?";
        const segs = Array.isArray(ctx.sponsorblock) ? ctx.sponsorblock.length : 0;
        const msg = "Plugin #" + count + ": " + ctx.video_id + " (likes=" + likes + ", sb=" + segs + ")";
        ytforge.toast(msg);
        return msg;
    }
};
