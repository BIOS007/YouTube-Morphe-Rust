package app.ytforge.bridge;

import android.app.Activity;
import android.content.Context;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.TextView;
import android.widget.Toast;

/**
 * Lightweight draggable mini-pill attached to the current Activity's DecorView
 * (requires no {@code SYSTEM_ALERT_WINDOW} permission).
 */
public final class FloatingPillOverlay {
    private static final String PILL_TAG = "ytforge_floating_pill";
    private static float savedX = -1f;
    private static float savedY = -1f;

    private FloatingPillOverlay() {}

    public static void sync(final Activity activity, final boolean enabled) {
        if (activity == null || activity.isFinishing()) return;
        ViewGroup decor = safeDecor(activity);
        if (decor == null) return;
        View existing = decor.findViewWithTag(PILL_TAG);
        if (!enabled) {
            if (existing != null) decor.removeView(existing);
            return;
        }
        if (existing != null) return;

        final TextView pill = new TextView(activity);
        pill.setTag(PILL_TAG);
        pill.setText("YTForge");
        pill.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        pill.setTypeface(Typeface.DEFAULT_BOLD);
        pill.setTextColor(Color.WHITE);
        int ph = dp(activity, 10);
        int pv = dp(activity, 6);
        pill.setPadding(ph, pv, ph, pv);

        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor("#DD1C1C1E"));
        bg.setCornerRadius(dp(activity, 20));
        bg.setStroke(dp(activity, 1), Color.parseColor("#FFFF4E45"));
        pill.setBackground(bg);
        pill.setElevation(dp(activity, 6));

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.gravity = Gravity.TOP | Gravity.START;
        pill.setX(savedX >= 0f ? savedX : dp(activity, 16));
        pill.setY(savedY >= 0f ? savedY : dp(activity, 140));

        pill.setOnTouchListener(new View.OnTouchListener() {
            float downX, downY, startX, startY;
            boolean moved;
            long downTime;

            @Override
            public boolean onTouch(View v, MotionEvent e) {
                switch (e.getActionMasked()) {
                    case MotionEvent.ACTION_DOWN:
                        downX = e.getRawX();
                        downY = e.getRawY();
                        startX = v.getX();
                        startY = v.getY();
                        moved = false;
                        downTime = System.currentTimeMillis();
                        return true;
                    case MotionEvent.ACTION_MOVE:
                        float dx = e.getRawX() - downX;
                        float dy = e.getRawY() - downY;
                        if (Math.abs(dx) > 8f || Math.abs(dy) > 8f) {
                            moved = true;
                        }
                        v.setX(Math.max(0f, startX + dx));
                        v.setY(Math.max(0f, startY + dy));
                        return true;
                    case MotionEvent.ACTION_UP:
                        savedX = v.getX();
                        savedY = v.getY();
                        long elapsed = System.currentTimeMillis() - downTime;
                        if (!moved && elapsed >= 600L) {
                            Toast.makeText(activity, "YTForge pill hidden (re-enable via App Shortcut)", Toast.LENGTH_SHORT).show();
                            decor.removeView(v);
                        } else if (!moved) {
                            YtForgeBridge.openSettings(activity);
                        }
                        return true;
                    default:
                        return false;
                }
            }
        });

        decor.addView(pill, lp);
    }

    public static void detach(final Activity activity) {
        ViewGroup decor = safeDecor(activity);
        if (decor == null) return;
        View existing = decor.findViewWithTag(PILL_TAG);
        if (existing != null) decor.removeView(existing);
    }

    private static ViewGroup safeDecor(Activity activity) {
        try {
            if (activity.getWindow() == null) return null;
            View v = activity.getWindow().getDecorView();
            return (v instanceof ViewGroup) ? (ViewGroup) v : null;
        } catch (Throwable t) {
            return null;
        }
    }

    private static int dp(Context ctx, int value) {
        return Math.round(TypedValue.applyDimension(
                TypedValue.COMPLEX_UNIT_DIP, value, ctx.getResources().getDisplayMetrics()));
    }
}
