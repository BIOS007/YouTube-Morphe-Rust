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

/**
 * Renders declarative JSON UI-op batches emitted by Rust ({@code ui_wire.rs}).
 */
public final class YtForgeUiRenderer {
    private static final int BG_DARK = Color.parseColor("#0F0F0F");
    private static final int CARD_BG = Color.parseColor("#1C1C1E");
    private static final int ACCENT = Color.parseColor("#FF4E45");
    private static final int TEXT_PRIMARY = Color.parseColor("#F5F5F7");
    private static final int TEXT_SECONDARY = Color.parseColor("#AAAAAA");
    private static final int BORDER = Color.parseColor("#2E2E32");

    private static Dialog activeDialog = null;

    private YtForgeUiRenderer() {}

    public static void show(final Activity activity, final String initialScreenId) {
        if (activity == null || activity.isFinishing()) return;
        if (activeDialog != null && activeDialog.isShowing()) {
            try {
                activeDialog.dismiss();
            } catch (Throwable ignored) {}
        }

        final Dialog dialog = new Dialog(activity);
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);
        activeDialog = dialog;

        final LinearLayout root = new LinearLayout(activity);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(BG_DARK);
        int pad = dp(activity, 16);
        root.setPadding(pad, pad, pad, pad);

        final LinearLayout header = new LinearLayout(activity);
        header.setOrientation(LinearLayout.VERTICAL);
        root.addView(header, wrapParams());

        final ScrollView scroll = new ScrollView(activity);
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

        Button closeBtn = makeButton(activity, "Close", false);
        closeBtn.setOnClickListener(v -> dialog.dismiss());
        LinearLayout.LayoutParams closeLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        closeLp.topMargin = dp(activity, 10);
        root.addView(closeBtn, closeLp);

        dialog.setContentView(root);
        Window win = dialog.getWindow();
        if (win != null) {
            win.setBackgroundDrawable(rounded(BG_DARK, dp(activity, 16), BORDER));
            int width = (int) (activity.getResources().getDisplayMetrics().widthPixels * 0.94f);
            int height = (int) (activity.getResources().getDisplayMetrics().heightPixels * 0.86f);
            win.setLayout(width, height);
        }
        dialog.show();

        if (!YtForgeNative.isLoaded() || !YtForgeBridge.isNativeReady()) {
            TextView tv = makeText(activity, "YTForge native library is not ready yet.\n"
                    + (YtForgeNative.getLoadError() != null ? YtForgeNative.getLoadError() : "Initializing..."),
                    14, TEXT_PRIMARY, false);
            content.addView(tv);
            return;
        }

        YtForgeBridge.runOnWorker(() -> {
            String json = YtForgeNative.nativeGetUi(initialScreenId);
            YtForgeBridge.runOnMain(() -> renderJsonScreen(activity, dialog, header, scroll, content, json));
        });
    }

    private static void dispatchAction(
            final Activity activity,
            final Dialog dialog,
            final LinearLayout header,
            final ScrollView scroll,
            final LinearLayout content,
            final String screenId,
            final String actionId,
            final String value
    ) {
        YtForgeBridge.runOnWorker(() -> {
            String resJson = YtForgeNative.nativeInvoke(screenId, actionId, value);
            YtForgeBridge.runOnMain(() -> {
                try {
                    JSONObject res = new JSONObject(resJson);
                    String toast = res.optString("toast", null);
                    if (toast != null && !toast.isEmpty() && !"null".equals(toast)) {
                        Toast.makeText(activity, toast, Toast.LENGTH_SHORT).show();
                    }
                    if (res.has("floating_pill_enabled")) {
                        YtForgeBridge.syncPillFromNative(res.optBoolean("floating_pill_enabled", true));
                    }
                    JSONObject screen = res.optJSONObject("screen");
                    if (screen != null && dialog.isShowing()) {
                        renderJsonScreen(activity, dialog, header, scroll, content, screen.toString());
                        if ("switch_tab".equals(actionId)) {
                            scroll.scrollTo(0, 0);
                        }
                    }
                } catch (Throwable t) {
                    Toast.makeText(activity, "YTForge UI error: " + t.getMessage(), Toast.LENGTH_SHORT).show();
                }
            });
        });
    }

    private static void renderJsonScreen(
            final Activity activity,
            final Dialog dialog,
            final LinearLayout header,
            final ScrollView scroll,
            final LinearLayout content,
            final String json
    ) {
        if (!dialog.isShowing()) return;
        header.removeAllViews();
        content.removeAllViews();
        try {
            final JSONObject screen = new JSONObject(json);
            final String screenId = screen.optString("screen_id", "settings");

            TextView title = makeText(activity, screen.optString("title", "YTForge"), 19, TEXT_PRIMARY, true);
            header.addView(title);
            TextView subtitle = makeText(activity, screen.optString("subtitle", ""), 12, TEXT_SECONDARY, false);
            LinearLayout.LayoutParams subLp = wrapParams();
            subLp.bottomMargin = dp(activity, 10);
            header.addView(subtitle, subLp);

            // Pinned tabs (stay visible while scrolling)
            JSONArray tabs = screen.optJSONArray("tabs");
            if (tabs != null && tabs.length() > 0) {
                LinearLayout tabRow = new LinearLayout(activity);
                tabRow.setOrientation(LinearLayout.HORIZONTAL);
                for (int i = 0; i < tabs.length(); i++) {
                    JSONObject tab = tabs.getJSONObject(i);
                    final String tabId = tab.optString("id");
                    boolean active = tab.optBoolean("active", false);
                    Button tb = makeButton(activity, tab.optString("label", tabId), active);
                    tb.setAllCaps(false);
                    LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, dp(activity, 38), 1f);
                    if (i > 0) lp.leftMargin = dp(activity, 6);
                    tb.setOnClickListener(v -> dispatchAction(activity, dialog, header, scroll, content, screenId, "switch_tab", tabId));
                    tabRow.addView(tb, lp);
                }
                LinearLayout.LayoutParams trLp = wrapParams();
                trLp.bottomMargin = dp(activity, 10);
                header.addView(tabRow, trLp);
            }

            // Sections
            JSONArray sections = screen.optJSONArray("sections");
            if (sections != null) {
                for (int i = 0; i < sections.length(); i++) {
                    JSONObject sec = sections.getJSONObject(i);
                    TextView secTitle = makeText(activity, sec.optString("title", ""), 13, ACCENT, true);
                    LinearLayout.LayoutParams stLp = wrapParams();
                    stLp.topMargin = dp(activity, 6);
                    stLp.bottomMargin = dp(activity, 6);
                    content.addView(secTitle, stLp);

                    LinearLayout card = new LinearLayout(activity);
                    card.setOrientation(LinearLayout.VERTICAL);
                    card.setBackground(rounded(CARD_BG, dp(activity, 12), BORDER));
                    int cp = dp(activity, 12);
                    card.setPadding(cp, cp, cp, cp);

                    JSONArray nodes = sec.optJSONArray("nodes");
                    if (nodes != null) {
                        for (int j = 0; j < nodes.length(); j++) {
                            JSONObject node = nodes.getJSONObject(j);
                            View v = renderNode(activity, dialog, header, scroll, content, screenId, node);
                            LinearLayout.LayoutParams nlp = wrapParams();
                            if (j > 0) nlp.topMargin = dp(activity, 10);
                            card.addView(v, nlp);
                        }
                    }
                    content.addView(card, wrapParams());
                }
            }
        } catch (Throwable t) {
            content.addView(makeText(activity, "Failed to render UI: " + t.getMessage(), 13, ACCENT, false));
        }
    }

    private static View renderNode(
            final Activity activity,
            final Dialog dialog,
            final LinearLayout header,
            final ScrollView scroll,
            final LinearLayout content,
            final String screenId,
            final JSONObject node
    ) {
        String kind = node.optString("kind", "");
        if ("toggle".equals(kind)) {
            final String id = node.optString("id");
            LinearLayout row = new LinearLayout(activity);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setGravity(Gravity.CENTER_VERTICAL);

            LinearLayout texts = new LinearLayout(activity);
            texts.setOrientation(LinearLayout.VERTICAL);
            texts.addView(makeText(activity, node.optString("label"), 15, TEXT_PRIMARY, true));
            String desc = node.optString("description", "");
            if (!desc.isEmpty()) {
                texts.addView(makeText(activity, desc, 12, TEXT_SECONDARY, false));
            }
            row.addView(texts, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

            Switch sw = new Switch(activity);
            sw.setChecked(node.optBoolean("checked", false));
            sw.setOnCheckedChangeListener((btn, checked) ->
                    dispatchAction(activity, dialog, header, scroll, content, screenId, id, checked ? "true" : "false"));
            row.addView(sw);
            return row;
        }
        if ("action_button".equals(kind)) {
            final String id = node.optString("id");
            boolean primary = "primary".equals(node.optString("style", ""));
            Button btn = makeButton(activity, node.optString("label"), primary);
            btn.setAllCaps(false);
            btn.setOnClickListener(v -> dispatchAction(activity, dialog, header, scroll, content, screenId, id, ""));
            return btn;
        }
        if ("status_row".equals(kind)) {
            LinearLayout row = new LinearLayout(activity);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.addView(makeText(activity, node.optString("label"), 13, TEXT_SECONDARY, false),
                    new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
            TextView val = makeText(activity, node.optString("value"), 13, TEXT_PRIMARY, true);
            val.setGravity(Gravity.END);
            row.addView(val, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1.4f));
            return row;
        }
        if ("text_input".equals(kind)) {
            LinearLayout box = new LinearLayout(activity);
            box.setOrientation(LinearLayout.VERTICAL);
            box.addView(makeText(activity, node.optString("label"), 13, TEXT_PRIMARY, true));
            final EditText edit = new EditText(activity);
            edit.setText(node.optString("value", ""));
            edit.setHint(node.optString("hint", ""));
            edit.setTextColor(TEXT_PRIMARY);
            edit.setHintTextColor(TEXT_SECONDARY);
            edit.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
            edit.setBackground(rounded(BG_DARK, dp(activity, 8), BORDER));
            int ep = dp(activity, 10);
            edit.setPadding(ep, ep, ep, ep);
            LinearLayout.LayoutParams elp = wrapParams();
            elp.topMargin = dp(activity, 6);
            box.addView(edit, elp);

            final String actionId = node.optString("action_id");
            Button go = makeButton(activity, node.optString("action_label", "Run"), true);
            go.setAllCaps(false);
            LinearLayout.LayoutParams glp = wrapParams();
            glp.topMargin = dp(activity, 6);
            go.setOnClickListener(v -> dispatchAction(
                    activity, dialog, header, scroll, content, screenId, actionId, edit.getText().toString()));
            box.addView(go, glp);
            return box;
        }
        // info_card fallback
        LinearLayout box = new LinearLayout(activity);
        box.setOrientation(LinearLayout.VERTICAL);
        String badge = node.optString("badge", "");
        String titleText = badge.isEmpty()
                ? node.optString("title", "")
                : "[" + badge + "] " + node.optString("title", "");
        box.addView(makeText(activity, titleText, 14, TEXT_PRIMARY, true));
        String body = node.optString("body", "");
        if (!body.isEmpty()) {
            TextView bv = makeText(activity, body, 12, TEXT_SECONDARY, false);
            LinearLayout.LayoutParams blp = wrapParams();
            blp.topMargin = dp(activity, 4);
            box.addView(bv, blp);
        }
        return box;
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
        btn.setBackground(rounded(primary ? ACCENT : Color.parseColor("#2A2A2D"), dp(ctx, 10), BORDER));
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
}
