package com.orkestri.wire;

import android.content.Context;
import android.os.Build;
import android.os.VibrationEffect;
import android.os.Vibrator;

/// Own (owner request 2026-11-27, BUGS #344): the page's touches felt by name, with the phone's own tuned effects
/// (predefined clicks and, where the motor has them, composed primitives) instead of raw millisecond pulses, which many
/// motors are too slow to make felt under ~20 ms.
final class Haptics {
    private Haptics() {}

    static void play(Context c, String name) {
        Vibrator v = c.getSystemService(Vibrator.class);
        if (v == null || !v.hasVibrator()) return;
        VibrationEffect e = composed(v, name);
        if (e == null) e = fallback(name);
        try { v.vibrate(e); } catch (Exception ignored) {}
    }

    /// The richer effects, from primitives (Android 11+ and a motor that has them all).
    private static VibrationEffect composed(Vibrator v, String name) {
        if (Build.VERSION.SDK_INT < 30) return null;
        int[] p;
        switch (name) {
            case "connect": p = new int[] { VibrationEffect.Composition.PRIMITIVE_QUICK_RISE, VibrationEffect.Composition.PRIMITIVE_CLICK }; break;
            case "snap": p = new int[] { VibrationEffect.Composition.PRIMITIVE_CLICK, VibrationEffect.Composition.PRIMITIVE_QUICK_FALL }; break;
            case "success": p = new int[] { VibrationEffect.Composition.PRIMITIVE_CLICK, VibrationEffect.Composition.PRIMITIVE_CLICK }; break;
            case "error": p = new int[] { VibrationEffect.Composition.PRIMITIVE_THUD, VibrationEffect.Composition.PRIMITIVE_THUD }; break;
            case "delete": p = new int[] { VibrationEffect.Composition.PRIMITIVE_QUICK_FALL, VibrationEffect.Composition.PRIMITIVE_THUD }; break;
            case "rise": p = new int[] { VibrationEffect.Composition.PRIMITIVE_SLOW_RISE }; break;
            case "send": p = new int[] { VibrationEffect.Composition.PRIMITIVE_QUICK_RISE }; break;
            case "alert": p = new int[] { VibrationEffect.Composition.PRIMITIVE_SPIN, VibrationEffect.Composition.PRIMITIVE_CLICK }; break;
            case "lift": p = new int[] { VibrationEffect.Composition.PRIMITIVE_SPIN }; break;
            default: return null;
        }
        if (!v.areAllPrimitivesSupported(p)) return null;
        VibrationEffect.Composition comp = VibrationEffect.startComposition();
        for (int k = 0; k < p.length; k++) comp.addPrimitive(p[k], k == p.length - 1 ? 1f : .7f, k == 0 ? 0 : 60);
        return comp.compose();
    }

    /// Every phone: the predefined clicks, or a shaped waveform.
    private static VibrationEffect fallback(String name) {
        switch (name) {
            case "tick": return VibrationEffect.createPredefined(VibrationEffect.EFFECT_TICK);
            case "click": case "drop": case "send": return VibrationEffect.createPredefined(VibrationEffect.EFFECT_CLICK);
            case "heavy": case "lift": return VibrationEffect.createPredefined(VibrationEffect.EFFECT_HEAVY_CLICK);
            case "success": case "snap": return VibrationEffect.createPredefined(VibrationEffect.EFFECT_DOUBLE_CLICK);
            case "connect": return VibrationEffect.createWaveform(new long[] { 0, 18, 50, 30 }, new int[] { 0, 110, 0, 255 }, -1);
            case "rise": return VibrationEffect.createWaveform(new long[] { 0, 40, 40 }, new int[] { 0, 90, 220 }, -1);
            case "error": return VibrationEffect.createWaveform(new long[] { 0, 45, 70, 45 }, new int[] { 0, 255, 0, 200 }, -1);
            case "delete": return VibrationEffect.createWaveform(new long[] { 0, 30, 40, 60 }, new int[] { 0, 200, 0, 255 }, -1);
            case "alert": return VibrationEffect.createWaveform(new long[] { 0, 40, 60, 40, 60, 70 }, new int[] { 0, 180, 0, 180, 0, 255 }, -1);
            default: return VibrationEffect.createPredefined(VibrationEffect.EFFECT_CLICK);
        }
    }
}
