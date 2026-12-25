package app.ytforge.bridge;

import android.app.Activity;
import android.app.Dialog;
import android.content.Context;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.text.InputType;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.Switch;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.lang.ref.WeakReference;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Renders declarative JSON UI-op batches emitted by Rust ({@code ui_wire.rs}).
 * Safe across screen rotation and rapid tab/action switching.
 */
public final class YtForgeUiRenderer {
    private static final int BG_DARK = Color.parseColor("#0F0F0F");
    private static final int CARD_BG = Color.parseColor("#1C1C1E");
    private static final int ACCENT = Color.parseColor("#FF4E45");
    private static final int BUTTON_MUTED = Color.parseColor("#2A2A2D");
    private static final int TEXT_PRIMARY = Color.parseColor("#F5F5F7");
    private static final int TEXT_SECONDARY = Color.parseColor("#AAAAAA");
    private static final int BORDER = Color.parseColor("#2E2E32");

    private static final AtomicInteger RENDER_GEN = new AtomicInteger(0);
    private static WeakReference<Dialog> activeDialogRef = new WeakReference<>(null);
    private static WeakReference<Activity> activeActivityRef = new WeakReference<>(null);

    private YtForgeUiRenderer() {}

    public static void dismissIfShowingFor(final Activity activity) {
        Dialog cur = activeDialogRef.get();
        Activity owner = activeActivityRef.get();
        if (cur != null && owner == activity) {
            RENDER_GEN.incrementAndGet();
            try {
                if (cur.isShowing()) cur.dismiss();
            } catch (Throwable ignored) {}
            activeDialogRef = new WeakReference<>(null);
            activeActivityRef = new WeakReference<>(null);
        }
    }

    public static void show(final Activity activity, final String initialScreenId) {
        if (!YtForgeBridge.isActivityAlive(activity)) return;
        dismissActiveDialog();

        final int sessionGen = RENDER_GEN.incrementAndGet();
        final AtomicBoolean inFlight = new AtomicBoolean(false);
        final Dialog dialog = new Dialog(activity);
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);
        activeDialogRef = new WeakReference<>(dialog);
        activeActivityRef = new WeakReference<>(activity);

        dialog.setOnDismissListener(d -> {
            if (activeDialogRef.get() == d) {
                RENDER_GEN.incrementAndGet();
                activeDialogRef = new WeakReference<>(null);
                activeActivityRef = new WeakReference<>(null);
            }
        });

        final LinearLayout root = new LinearLayout(activity);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(BG_DARK);
        int pad = dp(activity, 16);
        root.setPadding(pad, pad, pad, pad);

        final LinearLayout header = new LinearLayout(activity);
        header.setOrientation(LinearLayout.VERTICAL);
        root.addView(header, wrapParams());

        final TextView loadingBanner = makeText(activity, "", 12, ACCENT, true);
        loadingBanner.setGravity(Gravity.CENTER);
        loadingBanner.setBackground(rounded(CARD_BG, dp(activity, 8), BORDER));
        int lbp = dp(activity, 6);
        loadingBanner.setPadding(lbp, lbp, lbp, lbp);
        loadingBanner.setVisibility(View.GONE);
        LinearLayout.LayoutParams lbLp = wrapParams();
        lbLp.bottomMargin = dp(activity, 8);
        root.addView(loadingBanner, lbLp);

        final ScrollView scroll = new ScrollView(activity);
        scroll.setVerticalScrollBarEnabled(true);
        final LinearLayout content = new LinearLayout(activity);
        content.setOrientation(LinearLayout.VERTICAL);
        scroll.addView(content, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        ));

        root.addView(scroll, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                0,
                1f
        ));

        final Button closeBtn = makeButton(activity, closeLabel(YtForgeBridge.isThai()), false);
        closeBtn.setAllCaps(false);
        closeBtn.setOnClickListener(v -> safeDismiss(dialog));
        LinearLayout.LayoutParams closeLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        closeLp.topMargin = dp(activity, 10);
        root.addView(closeBtn, closeLp);

        try {
            dialog.setContentView(root);
            Window win = dialog.getWindow();
            if (win != null) {
                win.setBackgroundDrawable(rounded(BG_DARK, dp(activity, 16), BORDER));
                int width = (int) (activity.getResources().getDisplayMetrics().widthPixels * 0.94f);
                int height = (int) (activity.getResources().getDisplayMetrics().heightPixels * 0.86f);
                win.setLayout(width, height);
            }
            dialog.show();
        } catch (Throwable t) {
            safeDismiss(dialog);
            return;
        }

        if (!YtForgeNative.isLoaded() || !YtForgeBridge.isNativeReady()) {
            boolean th = YtForgeBridge.isThai();
            String msg = th
                    ? "กำลังเตรียมระบบ YTForge กรุณารอสักครู่...\n"
                    : "YTForge is still getting ready...\n";
            if (YtForgeNative.getLoadError() != null) {
                msg += YtForgeNative.getLoadError();
            }
            content.addView(makeText(activity, msg, 14, TEXT_PRIMARY, false));
            return;
        }

        final UiRefs refs = new UiRefs(activity, dialog, header, loadingBanner, scroll, content, closeBtn, inFlight, sessionGen);
        setLoading(refs, true, YtForgeBridge.isThai() ? "กำลังโหลด..." : "Loading...");
        YtForgeBridge.runOnWorker(() -> {
            String json = YtForgeNative.nativeGetUi(initialScreenId);
            YtForgeBridge.runOnMain(() -> {
                if (!isSessionAlive(refs)) return;
                setLoading(refs, false, null);
                renderJsonScreen(refs, json);
            });
        });
    }

    private static void dispatchAction(
            final UiRefs refs,
            final String screenId,
            final String actionId,
            final String value
    ) {
        if (!isSessionAlive(refs)) return;
        if (!refs.inFlight.compareAndSet(false, true)) return;

        final boolean th = YtForgeBridge.isThai();
        final String loadingMsg = loadingLabelForAction(actionId, th);
        setLoading(refs, true, loadingMsg);

        if (isSlowAction(actionId)) {
            Toast.makeText(refs.activity, loadingMsg, Toast.LENGTH_SHORT).show();
        }

        YtForgeBridge.runOnWorker(() -> {
            String resJson = YtForgeNative.nativeInvoke(screenId, actionId, value);
            YtForgeBridge.runOnMain(() -> {
                refs.inFlight.set(false);
                if (!isSessionAlive(refs)) return;
                setLoading(refs, false, null);
                try {
                    JSONObject res = new JSONObject(resJson);
                    String lang = res.optString("lang", "");
                    if (!lang.isEmpty()) {
                        YtForgeBridge.setEffectiveLanguage(refs.activity.getApplication(), lang);
                    }
                    String toast = res.optString("toast", null);
                    if (toast != null && !toast.isEmpty() && !"null".equals(toast)) {
                        Toast.makeText(refs.activity, toast, Toast.LENGTH_SHORT).show();
                    }
                    if (res.has("floating_pill_enabled")) {
                        YtForgeBridge.syncPillFromNative(res.optBoolean("floating_pill_enabled", false));
                    }
                    final String exportPath = res.optString("export_file_path", "");
                    final String exportName = res.optString("export_file_name", "");
                    if (exportPath != null && !exportPath.isEmpty() && !"null".equals(exportPath)) {
                        final Context appCtx = refs.activity.getApplicationContext();
                        final boolean isTh = YtForgeBridge.isThai();
                        YtForgeBridge.runOnWorker(() -> {
                            String saved = YtForgeStorage.exportToDownloads(appCtx, exportPath, exportName);
                            YtForgeBridge.runOnMain(() -> {
                                String msg = (saved != null)
                                        ? (isTh ? "บันทึกแล้ว: " + saved : "Saved: " + saved)
                                        : (isTh ? "บันทึกไฟล์ไม่สำเร็จ" : "Failed to save file");
                                Toast.makeText(appCtx, msg, Toast.LENGTH_LONG).show();
                            });
                        });
                    }
                    JSONObject screen = res.optJSONObject("screen");
                    if (screen != null) {
                        renderJsonScreen(refs, screen.toString());
                        if ("switch_tab".equals(actionId)
                                || "back_to_settings".equals(actionId)
                                || "toggle_developer_mode".equals(actionId)) {
                            refs.scroll.scrollTo(0, 0);
                        }
                    }
                } catch (Throwable t) {
                    String prefix = YtForgeBridge.isThai() ? "เกิดข้อผิดพลาด: " : "YTForge error: ";
                    Toast.makeText(refs.activity, prefix + t.getMessage(), Toast.LENGTH_SHORT).show();
                }
            });
        });
    }

    private static void renderJsonScreen(final UiRefs refs, final String json) {
        if (!isSessionAlive(refs)) return;
        refs.header.removeAllViews();
        refs.content.removeAllViews();
        try {
            final JSONObject screen = new JSONObject(json);
            final String screenId = screen.optString("screen_id", "settings");
            final String lang = screen.optString("lang", "");
            if (!lang.isEmpty()) {
                YtForgeBridge.setEffectiveLanguage(refs.activity.getApplication(), lang);
            }
            refs.closeBtn.setText(closeLabel(YtForgeBridge.isThai()));

            TextView title = makeText(refs.activity, screen.optString("title", "YTForge"), 19, TEXT_PRIMARY, true);
            refs.header.addView(title);
            TextView subtitle = makeText(refs.activity, screen.optString("subtitle", ""), 12, TEXT_SECONDARY, false);
            LinearLayout.LayoutParams subLp = wrapParams();
            subLp.bottomMargin = dp(refs.activity, 10);
            refs.header.addView(subtitle, subLp);

            // Pinned tabs stay above ScrollView in Developer Mode; completely hidden in Simple Mode.
            JSONArray tabs = screen.optJSONArray("tabs");
            if (tabs != null && tabs.length() > 0) {
                LinearLayout tabRow = new LinearLayout(refs.activity);
                tabRow.setOrientation(LinearLayout.HORIZONTAL);
                for (int i = 0; i < tabs.length(); i++) {
                    JSONObject tab = tabs.getJSONObject(i);
                    final String tabId = tab.optString("id");
                    boolean active = tab.optBoolean("active", false);
                    Button tb = makeButton(refs.activity, tab.optString("label", tabId), active);
                    tb.setAllCaps(false);
                    LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, dp(refs.activity, 38), 1f);
                    if (i > 0) lp.leftMargin = dp(refs.activity, 6);
                    tb.setOnClickListener(v -> dispatchAction(refs, screenId, "switch_tab", tabId));
                    tabRow.addView(tb, lp);
                }
                LinearLayout.LayoutParams trLp = wrapParams();
                trLp.bottomMargin = dp(refs.activity, 10);
                refs.header.addView(tabRow, trLp);
            }

            // Sections
            JSONArray sections = screen.optJSONArray("sections");
            if (sections != null) {
                for (int i = 0; i < sections.length(); i++) {
                    JSONObject sec = sections.getJSONObject(i);
                    TextView secTitle = makeText(refs.activity, sec.optString("title", ""), 13, ACCENT, true);
                    LinearLayout.LayoutParams stLp = wrapParams();
                    stLp.topMargin = dp(refs.activity, i == 0 ? 2 : 10);
                    stLp.bottomMargin = dp(refs.activity, 6);
                    refs.content.addView(secTitle, stLp);

                    LinearLayout card = new LinearLayout(refs.activity);
                    card.setOrientation(LinearLayout.VERTICAL);
                    card.setBackground(rounded(CARD_BG, dp(refs.activity, 12), BORDER));
                    int cp = dp(refs.activity, 12);
                    card.setPadding(cp, cp, cp, cp);

                    JSONArray nodes = sec.optJSONArray("nodes");
                    if (nodes != null) {
                        for (int j = 0; j < nodes.length(); j++) {
                            JSONObject node = nodes.getJSONObject(j);
                            View v = renderNode(refs, screenId, node);
                            LinearLayout.LayoutParams nlp = wrapParams();
                            if (j > 0) nlp.topMargin = dp(refs.activity, 12);
                            card.addView(v, nlp);
                        }
                    }
                    refs.content.addView(card, wrapParams());
                }
            }
        } catch (Throwable t) {
            refs.content.addView(makeText(refs.activity, "Failed to render UI: " + t.getMessage(), 13, ACCENT, false));
        }
    }

    private static View renderNode(final UiRefs refs, final String screenId, final JSONObject node) {
        final Context ctx = refs.activity;
        String kind = node.optString("kind", "");
        if ("toggle".equals(kind)) {
            final String id = node.optString("id");
            LinearLayout row = new LinearLayout(ctx);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setGravity(Gravity.CENTER_VERTICAL);

            LinearLayout texts = new LinearLayout(ctx);
            texts.setOrientation(LinearLayout.VERTICAL);
            texts.addView(makeText(ctx, node.optString("label"), 15, TEXT_PRIMARY, true));
            String desc = node.optString("description", "");
            if (!desc.isEmpty()) {
                TextView dv = makeText(ctx, desc, 12, TEXT_SECONDARY, false);
                LinearLayout.LayoutParams dlp = wrapParams();
                dlp.topMargin = dp(ctx, 2);
                texts.addView(dv, dlp);
            }
            LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
            tlp.rightMargin = dp(ctx, 8);
            row.addView(texts, tlp);

            final Switch sw = new Switch(ctx);
            sw.setChecked(node.optBoolean("checked", false));
            sw.setOnCheckedChangeListener((btn, checked) ->
                    dispatchAction(refs, screenId, id, checked ? "true" : "false"));
            row.setOnClickListener(v -> {
                if (sw.isEnabled() && !refs.inFlight.get()) {
                    sw.performClick();
                }
            });
            row.addView(sw);
            return row;
        }
        if ("choice_row".equals(kind)) {
            final String id = node.optString("id");
            LinearLayout box = new LinearLayout(ctx);
            box.setOrientation(LinearLayout.VERTICAL);
            box.addView(makeText(ctx, node.optString("label"), 14, TEXT_PRIMARY, true));

            LinearLayout pills = new LinearLayout(ctx);
            pills.setOrientation(LinearLayout.HORIZONTAL);
            JSONArray options = node.optJSONArray("options");
            if (options != null) {
                for (int i = 0; i < options.length(); i++) {
                    JSONObject opt = options.optJSONObject(i);
                    if (opt == null) continue;
                    final String val = opt.optString("value", "");
                    boolean selected = opt.optBoolean("selected", false);
                    Button pill = makeButton(ctx, opt.optString("label", val), selected);
                    pill.setAllCaps(false);
                    pill.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
                    LinearLayout.LayoutParams plp = new LinearLayout.LayoutParams(0, dp(ctx, 38), 1f);
                    if (i > 0) plp.leftMargin = dp(ctx, 6);
                    pill.setOnClickListener(v -> dispatchAction(refs, screenId, id, val));
                    pills.addView(pill, plp);
                }
            }
            LinearLayout.LayoutParams rlp = wrapParams();
            rlp.topMargin = dp(ctx, 8);
            box.addView(pills, rlp);
            return box;
        }
        if ("action_button".equals(kind)) {
            final String id = node.optString("id");
            boolean primary = "primary".equals(node.optString("style", ""));
            Button btn = makeButton(ctx, node.optString("label"), primary);
            btn.setAllCaps(false);
            btn.setOnClickListener(v -> dispatchAction(refs, screenId, id, ""));
            return btn;
        }
        if ("status_row".equals(kind)) {
            LinearLayout row = new LinearLayout(ctx);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.addView(makeText(ctx, node.optString("label"), 13, TEXT_SECONDARY, false),
                    new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
            TextView val = makeText(ctx, node.optString("value"), 13, TEXT_PRIMARY, true);
            val.setGravity(Gravity.END);
            row.addView(val, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1.4f));
            return row;
        }
        if ("text_input".equals(kind)) {
            LinearLayout box = new LinearLayout(ctx);
            box.setOrientation(LinearLayout.VERTICAL);
            box.addView(makeText(ctx, node.optString("label"), 13, TEXT_PRIMARY, true));
            final EditText edit = new EditText(ctx);
            edit.setText(node.optString("value", ""));
            edit.setHint(node.optString("hint", ""));
            edit.setTextColor(TEXT_PRIMARY);
            edit.setHintTextColor(TEXT_SECONDARY);
            edit.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
            edit.setBackground(rounded(BG_DARK, dp(ctx, 8), BORDER));
            int ep = dp(ctx, 10);
            edit.setPadding(ep, ep, ep, ep);
            LinearLayout.LayoutParams elp = wrapParams();
            elp.topMargin = dp(ctx, 6);
            box.addView(edit, elp);

            final String actionId = node.optString("action_id");
            Button go = makeButton(ctx, node.optString("action_label", "Run"), true);
            go.setAllCaps(false);
            LinearLayout.LayoutParams glp = wrapParams();
            glp.topMargin = dp(ctx, 6);
            go.setOnClickListener(v -> dispatchAction(refs, screenId, actionId, edit.getText().toString()));
            box.addView(go, glp);
            return box;
        }
        // info_card fallback
        LinearLayout box = new LinearLayout(ctx);
        box.setOrientation(LinearLayout.VERTICAL);
        String badge = node.optString("badge", "");
        String titleText = badge.isEmpty()
                ? node.optString("title", "")
                : "[" + badge + "] " + node.optString("title", "");
        box.addView(makeText(ctx, titleText, 14, TEXT_PRIMARY, true));
        String body = node.optString("body", "");
        if (!body.isEmpty()) {
            TextView bv = makeText(ctx, body, 12, TEXT_SECONDARY, false);
            LinearLayout.LayoutParams blp = wrapParams();
            blp.topMargin = dp(ctx, 4);
            box.addView(bv, blp);
        }
        return box;
    }

    private static void setLoading(UiRefs refs, boolean loading, String message) {
        if (loading && message != null && !message.isEmpty()) {
            refs.loadingBanner.setText(message);
            refs.loadingBanner.setVisibility(View.VISIBLE);
        } else {
            refs.loadingBanner.setVisibility(View.GONE);
        }
        refs.header.setAlpha(loading ? 0.72f : 1f);
        refs.content.setAlpha(loading ? 0.72f : 1f);
        setControlsEnabled(refs.header, !loading);
        setControlsEnabled(refs.content, !loading);
    }

    private static void setControlsEnabled(View view, boolean enabled) {
        if (view instanceof Button || view instanceof Switch || view instanceof EditText) {
            view.setEnabled(enabled);
        }
        if (view instanceof ViewGroup) {
            ViewGroup vg = (ViewGroup) view;
            for (int i = 0; i < vg.getChildCount(); i++) {
                setControlsEnabled(vg.getChildAt(i), enabled);
            }
        }
    }

    private static boolean isSlowAction(String actionId) {
        return "lookup_video".equals(actionId)
                || "lookup_sample".equals(actionId)
                || "sync_registry".equals(actionId)
                || "inspect_streams".equals(actionId);
    }

    private static String loadingLabelForAction(String actionId, boolean th) {
        if ("lookup_video".equals(actionId) || "lookup_sample".equals(actionId)) {
            return th ? "กำลังตรวจสอบข้อมูลคลิป..." : "Inspecting video...";
        }
        if ("inspect_streams".equals(actionId)) {
            return th ? "กำลังตรวจสอบลิงก์ไฟล์..." : "Inspecting streams...";
        }
        if ("download_stream".equals(actionId)) {
            return th ? "กำลังเริ่มดาวน์โหลด..." : "Starting download...";
        }
        if ("sync_registry".equals(actionId)) {
            return th ? "กำลังซิงก์ปลั๊กอิน..." : "Syncing plugins...";
        }
        if ("reload_plugins".equals(actionId)) {
            return th ? "กำลังโหลดปลั๊กอิน..." : "Reloading plugins...";
        }
        return th ? "กำลังดำเนินการ..." : "Working...";
    }

    private static String closeLabel(boolean th) {
        return th ? "ปิด" : "Close";
    }

    private static boolean isSessionAlive(UiRefs refs) {
        return refs.sessionGen == RENDER_GEN.get()
                && activeDialogRef.get() == refs.dialog
                && YtForgeBridge.isActivityAlive(refs.activity)
                && refs.dialog.isShowing();
    }

    private static void dismissActiveDialog() {
        Dialog cur = activeDialogRef.get();
        if (cur != null) {
            safeDismiss(cur);
            activeDialogRef = new WeakReference<>(null);
            activeActivityRef = new WeakReference<>(null);
        }
    }

    private static void safeDismiss(Dialog dialog) {
        try {
            if (dialog != null && dialog.isShowing()) {
                dialog.dismiss();
            }
        } catch (Throwable ignored) {}
    }

    private static TextView makeText(Context ctx, String text, int sp, int color, boolean bold) {
        TextView tv = new TextView(ctx);
        tv.setText(text);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        tv.setTextColor(color);
        if (bold) tv.setTypeface(Typeface.DEFAULT_BOLD);
        return tv;
    }

    private static Button makeButton(Context ctx, String label, boolean primary) {
        Button btn = new Button(ctx);
        btn.setText(label);
        btn.setTextColor(primary ? Color.WHITE : TEXT_PRIMARY);
        btn.setBackground(rounded(primary ? ACCENT : BUTTON_MUTED, dp(ctx, 10), BORDER));
        return btn;
    }

    private static GradientDrawable rounded(int fill, int radiusPx, int stroke) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(fill);
        d.setCornerRadius(radiusPx);
        d.setStroke(Math.max(1, radiusPx / 12), stroke);
        return d;
    }

    private static LinearLayout.LayoutParams wrapParams() {
        return new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
    }

    private static int dp(Context ctx, int value) {
        return Math.round(TypedValue.applyDimension(
                TypedValue.COMPLEX_UNIT_DIP, value, ctx.getResources().getDisplayMetrics()));
    }

    private static final class UiRefs {
        final Activity activity;
        final Dialog dialog;
        final LinearLayout header;
        final TextView loadingBanner;
        final ScrollView scroll;
        final LinearLayout content;
        final Button closeBtn;
        final AtomicBoolean inFlight;
        final int sessionGen;

        UiRefs(
                Activity activity,
                Dialog dialog,
                LinearLayout header,
                TextView loadingBanner,
                ScrollView scroll,
                LinearLayout content,
                Button closeBtn,
                AtomicBoolean inFlight,
                int sessionGen
        ) {
            this.activity = activity;
            this.dialog = dialog;
            this.header = header;
            this.loadingBanner = loadingBanner;
            this.scroll = scroll;
            this.content = content;
            this.closeBtn = closeBtn;
            this.inFlight = inFlight;
            this.sessionGen = sessionGen;
        }
    }
}
