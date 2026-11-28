package com.orkestri.wire;

import android.animation.ArgbEvaluator;
import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Shader;
import android.view.View;

/// Drawn over the camera's square: the outside dimmed, four corners where the QR code fits (breathing), and a pink line
/// sweeping down it; `found()` turns them green and closes them on the code.
final class QrFrame extends View {
    private final Paint corner = new Paint(Paint.ANTI_ALIAS_FLAG), shade = new Paint(), line = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();
    private final ValueAnimator sweep = ValueAnimator.ofFloat(0, 1), breathe = ValueAnimator.ofFloat(0, 1);
    private float closing;
    private boolean got;

    QrFrame(Context c) {
        super(c);
        corner.setStyle(Paint.Style.STROKE);
        corner.setStrokeWidth(Style.dp(c, 4));
        corner.setStrokeCap(Paint.Cap.ROUND);
        corner.setStrokeJoin(Paint.Join.ROUND);
        corner.setColor(Style.PINK);
        shade.setColor(0x66000000);
        sweep.setDuration(1700);
        sweep.setRepeatCount(ValueAnimator.INFINITE);
        sweep.setInterpolator(new android.view.animation.PathInterpolator(.45f, 0, .55f, 1));
        sweep.addUpdateListener(a -> invalidate());
        breathe.setDuration(1100);
        breathe.setRepeatCount(ValueAnimator.INFINITE);
        breathe.setRepeatMode(ValueAnimator.REVERSE);
        breathe.addUpdateListener(a -> invalidate());
    }

    @Override protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        sweep.start();
        breathe.start();
    }

    @Override protected void onDetachedFromWindow() {
        sweep.cancel();
        breathe.cancel();
        super.onDetachedFromWindow();
    }

    /// Ready for another code (after one that was not Orkestri's).
    void again() {
        got = false;
        closing = 0;
        corner.setColor(Style.PINK);
        sweep.start();
        invalidate();
    }

    void found() {
        got = true;
        sweep.cancel();
        ValueAnimator a = ValueAnimator.ofFloat(0, 1);
        a.setDuration(380);
        a.setInterpolator(new android.view.animation.OvershootInterpolator(2f));
        final ArgbEvaluator mix = new ArgbEvaluator();
        a.addUpdateListener(v -> {
            float f = (float) v.getAnimatedValue();
            closing = f;
            corner.setColor((int) mix.evaluate(Math.min(1, Math.max(0, f)), Style.PINK, Style.GREEN));
            invalidate();
        });
        a.start();
    }

    @Override protected void onDraw(Canvas c) {
        float w = getWidth(), h = getHeight();
        float b = (Float) breathe.getAnimatedValue();
        // The frame: 64% of the square, breathing by 3%, closing in by 8% when a code is found.
        float side = Math.min(w, h) * (0.64f - 0.03f * b - 0.08f * closing);
        float l = (w - side) / 2, t = (h - side) / 2, r = l + side, bt = t + side, arm = side * 0.2f, rad = side * 0.07f;
        path.reset();
        path.addRect(0, 0, w, h, Path.Direction.CW);
        path.addRoundRect(l, t, r, bt, rad, rad, Path.Direction.CCW);
        c.drawPath(path, shade);
        path.reset();
        path.moveTo(l, t + arm); path.lineTo(l, t + rad); path.quadTo(l, t, l + rad, t); path.lineTo(l + arm, t);
        path.moveTo(r - arm, t); path.lineTo(r - rad, t); path.quadTo(r, t, r, t + rad); path.lineTo(r, t + arm);
        path.moveTo(r, bt - arm); path.lineTo(r, bt - rad); path.quadTo(r, bt, r - rad, bt); path.lineTo(r - arm, bt);
        path.moveTo(l + arm, bt); path.lineTo(l + rad, bt); path.quadTo(l, bt, l, bt - rad); path.lineTo(l, bt - arm);
        c.drawPath(path, corner);
        if (!got) {
            float y = t + side * 0.08f + side * 0.84f * (Float) sweep.getAnimatedValue();
            line.setShader(new LinearGradient(l, 0, r, 0, new int[] { 0x00ff6b97, 0xffff6b97, 0x00ff6b97 }, null, Shader.TileMode.CLAMP));
            c.drawRect(l + side * 0.06f, y - Style.dp(getContext(), 1), r - side * 0.06f, y + Style.dp(getContext(), 1), line);
            line.setShader(new LinearGradient(0, y - side * 0.16f, 0, y, 0x00ff6b97, 0x33ff6b97, Shader.TileMode.CLAMP));
            c.drawRect(l + side * 0.06f, y - side * 0.16f, r - side * 0.06f, y, line);
        }
    }
}
