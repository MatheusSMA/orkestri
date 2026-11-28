package com.orkestri.wire;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.LayerDrawable;
import android.os.Build;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.widget.Button;
import android.widget.TextView;

/// The phone page's look (wire.html) for the app's own screens: its colours, Geist, its buttons and background.
final class Style {
    private Style() {}

    static final int BG = 0xff12051a, INK = 0xfff3e9f7, SOFT = 0xffcdb9d8, MUTE = 0xffa993b5, ACCENT = 0xffe23d6f,
        LINE = 0xff3d2448, CARD = 0xff170a1e, PINK = 0xffff6b97, PINK_TEXT = 0xffff8fb1, GREEN = 0xff4fd08a;
    private static final Typeface[] FACES = new Typeface[3];

    /// Geist at 400, 600 or 700 (the fonts the desktop app carries, packed into the app's assets by build.sh).
    static Typeface face(Context c, int weight) {
        int k = weight >= 700 ? 2 : weight >= 600 ? 1 : 0;
        if (FACES[k] == null) {
            try { FACES[k] = Typeface.createFromAsset(c.getAssets(), "geist-" + (k == 2 ? 700 : k == 1 ? 600 : 400) + ".ttf"); }
            catch (Exception e) { FACES[k] = k == 0 ? Typeface.DEFAULT : Typeface.DEFAULT_BOLD; }
        }
        return FACES[k];
    }

    static int dp(Context c, float v) {
        return Math.round(v * c.getResources().getDisplayMetrics().density);
    }

    /// The page's background: plum black with a purple glow at the top right and a wine one at the bottom left.
    static Drawable background(Context c) {
        int w = c.getResources().getDisplayMetrics().widthPixels;
        GradientDrawable top = new GradientDrawable();
        top.setGradientType(GradientDrawable.RADIAL_GRADIENT);
        top.setColors(new int[] { 0xff4b1670, 0x004b1670 });
        top.setGradientCenter(1.1f, -0.05f);
        top.setGradientRadius(w * 0.95f);
        GradientDrawable low = new GradientDrawable();
        low.setGradientType(GradientDrawable.RADIAL_GRADIENT);
        low.setColors(new int[] { 0xff6a1036, 0x006a1036 });
        low.setGradientCenter(-0.2f, 1.08f);
        low.setGradientRadius(w * 0.85f);
        return new LayerDrawable(new Drawable[] { new ColorDrawable(BG), top, low });
    }

    static GradientDrawable round(int fill, int stroke, float radius, Context c) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(fill);
        g.setCornerRadius(dp(c, radius));
        if (stroke != 0) g.setStroke(dp(c, 1), stroke);
        return g;
    }

    static TextView text(Context c, String s, float sp, int color, int weight) {
        TextView v = new TextView(c);
        v.setText(s);
        v.setTextSize(sp);
        v.setTextColor(color);
        v.setTypeface(face(c, weight));
        v.setGravity(Gravity.CENTER);
        v.setLineSpacing(0, 1.3f);
        return v;
    }

    /// `.big`: the pink button with its glow.
    static Button big(Context c, String s) {
        Button b = button(c, s, 16, 600, 0xffffffff);
        b.setBackground(round(ACCENT, 0, 16, c));
        b.setElevation(dp(c, 10));
        if (Build.VERSION.SDK_INT >= 28) { b.setOutlineSpotShadowColor(ACCENT); b.setOutlineAmbientShadowColor(ACCENT); }
        return b;
    }

    /// `.big.ghost`: dark, with a thin plum border.
    static Button ghost(Context c, String s) {
        Button b = button(c, s, 15, 500, INK);
        b.setBackground(round(0xcc1c0c24, LINE, 16, c));
        return b;
    }

    @SuppressLint("ClickableViewAccessibility")
    private static Button button(Context c, String s, float sp, int weight, int color) {
        Button b = new Button(c);
        b.setText(s);
        b.setAllCaps(false);
        b.setTextSize(sp);
        b.setTextColor(color);
        b.setTypeface(face(c, weight));
        b.setStateListAnimator(null);
        b.setLetterSpacing(0);
        // Pressed: it gives a little, as the page's buttons brighten.
        b.setOnTouchListener((v, e) -> {
            if (e.getAction() == MotionEvent.ACTION_DOWN) v.animate().scaleX(.97f).scaleY(.97f).setDuration(90).start();
            else if (e.getAction() == MotionEvent.ACTION_UP || e.getAction() == MotionEvent.ACTION_CANCEL) v.animate().scaleX(1).scaleY(1).setDuration(160).start();
            return false;
        });
        return b;
    }

    /// Shown with the page's entrance: rising a little while fading in, `delay` ms after the screen opens.
    static void enter(View v, long delay) {
        v.setAlpha(0);
        v.setTranslationY(dp(v.getContext(), 14));
        v.animate().alpha(1).translationY(0).setStartDelay(delay).setDuration(420)
            .setInterpolator(new android.view.animation.PathInterpolator(.2f, .8f, .2f, 1f)).start();
    }
}
