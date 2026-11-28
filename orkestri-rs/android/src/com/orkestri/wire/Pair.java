package com.orkestri.wire;

import android.Manifest;
import android.app.Activity;
import android.content.ClipboardManager;
import android.content.pm.PackageManager;
import android.graphics.Outline;
import android.text.InputFilter;
import android.text.InputType;
import android.view.Gravity;
import android.view.View;
import android.view.ViewOutlineProvider;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

/// The pairing screen, as the page's (wire.html `#s-pair`): the Orkestri icon floating, "Ler QR code", "Colar link" and
/// "Digitar o código". "Ler QR code" rises a card over it: the camera in a rounded square with the frame the QR code
/// fits in, and the two other ways under it. Also the screen while the PC is looked for, or did not answer.
final class Pair extends FrameLayout {
    interface Done { void paired(); }

    private final Activity a;
    private final Done done;
    private final LinearLayout column;
    private final TextView say, err;
    private final LinearLayout codeRow;
    private final EditText code;
    private final Button scanBtn, pasteBtn, typeBtn;
    private View shadeView, card;
    private Scanner scanner;
    private QrFrame frame;

    Pair(Activity a, Done done) {
        super(a);
        this.a = a;
        this.done = done;
        setBackground(Style.background(a));
        column = new LinearLayout(a);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setGravity(Gravity.CENTER_HORIZONTAL);
        int pad = dp(28);
        column.setPadding(pad, pad, pad, pad);
        addView(column, new LayoutParams(-1, -2, Gravity.CENTER));

        ImageView logo = new ImageView(a);
        logo.setImageResource(R.drawable.logo);
        logo.setElevation(dp(18));
        logo.setOutlineProvider(new ViewOutlineProvider() {
            @Override public void getOutline(View v, Outline o) { o.setRoundRect(dp(6), dp(6), v.getWidth() - dp(6), v.getHeight() - dp(6), dp(26)); }
        });
        if (android.os.Build.VERSION.SDK_INT >= 28) logo.setOutlineSpotShadowColor(Style.ACCENT);
        column.addView(logo, sized(112, 112, 0));
        // `.logo`: floats up and down (the page's `float`, 5 s).
        postDelayed(() -> floatLoop(logo, true), 600);

        column.addView(Style.text(a, "Orkestri Wire", 28, Style.INK, 700), sized(-1, -2, 18));
        say = Style.text(a, "Seu canvas, terminais e Lead no bolso. Leia o QR uma vez: funciona em casa e fora.", 15, Style.SOFT, 400);
        column.addView(say, sized(-1, -2, 8));

        codeRow = new LinearLayout(a);
        codeRow.setOrientation(LinearLayout.VERTICAL);
        code = new EditText(a);
        code.setHint("CÓDIGO");
        code.setHintTextColor(0xff8f7a9c);
        code.setTextColor(Style.INK);
        code.setTextSize(22);
        code.setLetterSpacing(.18f);
        code.setGravity(Gravity.CENTER);
        code.setTypeface(Style.face(a, 600));
        code.setSingleLine(true);
        code.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        code.setFilters(new InputFilter[] { new InputFilter.AllCaps(), new InputFilter.LengthFilter(16) });
        code.setImeOptions(EditorInfo.IME_ACTION_GO);
        code.setBackground(Style.round(0xeb1c0c24, Style.LINE, 16, a));
        code.setOnEditorActionListener((v, id, e) -> { find(); return true; });
        codeRow.addView(code, sized(-1, 54, 0));
        codeRow.setVisibility(GONE);
        column.addView(codeRow, sized(-1, -2, 24));

        scanBtn = Style.big(a, "Ler QR code");
        scanBtn.setOnClickListener(v -> openScan());
        column.addView(scanBtn, sized(-1, 54, 22));
        pasteBtn = Style.ghost(a, "Colar link do QR");
        pasteBtn.setOnClickListener(v -> paste());
        column.addView(pasteBtn, sized(-1, 50, 12));
        typeBtn = Style.ghost(a, "Digitar o código");
        typeBtn.setOnClickListener(v -> { if (codeRow.getVisibility() == VISIBLE) find(); else typeCode(); });
        column.addView(typeBtn, sized(-1, 50, 12));
        err = Style.text(a, "", 13.5f, Style.PINK_TEXT, 500);
        column.addView(err, sized(-1, -2, 14));

        for (int k = 0; k < column.getChildCount(); k++) Style.enter(column.getChildAt(k), 60L * k);
    }

    private int dp(float v) {
        return Style.dp(a, v);
    }

    private LinearLayout.LayoutParams sized(int w, int h, int top) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(w > 0 ? dp(w) : w, h > 0 ? dp(h) : h);
        lp.topMargin = dp(top);
        return lp;
    }

    private void floatLoop(View v, boolean up) {
        if (!isAttachedToWindow()) return;
        v.animate().translationY(up ? -dp(8) : 0).setStartDelay(0).setDuration(2500)
            .setInterpolator(new android.view.animation.AccelerateDecelerateInterpolator()).withEndAction(() -> floatLoop(v, !up)).start();
    }

    // ---- What the screen says ---------------------------------------------------------------------------------------
    /// The PC being looked for (`busy`), or why it did not answer: the buttons stay, so another way can be tried.
    void status(String text, boolean busy) {
        say.setText(text);
        say.setTextColor(busy ? Style.SOFT : Style.INK);
        scanBtn.setText(busy ? "Ler QR code" : "Tentar de novo");
        scanBtn.setOnClickListener(v -> { if (busy || !Wire.paired(a)) openScan(); else done.paired(); });
        if (!busy && Wire.paired(a)) {
            pasteBtn.setText("Ler outro QR");
            pasteBtn.setOnClickListener(v -> { Wire.forget(a); WatchService.update(a); openScan(); });
        }
        scanBtn.setVisibility(busy ? INVISIBLE : VISIBLE);
        pasteBtn.setVisibility(busy ? INVISIBLE : VISIBLE);
        typeBtn.setVisibility(busy ? INVISIBLE : VISIBLE);
    }

    private void error(String text) {
        err.setText(text);
        err.setTranslationX(dp(8));
        err.animate().translationX(0).setInterpolator(new android.view.animation.OvershootInterpolator(4)).setDuration(260).start();
        buzz("error");
    }

    private void buzz(String name) {
        Haptics.play(a, name);
    }

    // ---- The three ways -------------------------------------------------------------------------------------------
    private void paste() {
        ClipboardManager cb = a.getSystemService(ClipboardManager.class);
        CharSequence t = cb.hasPrimaryClip() && cb.getPrimaryClip().getItemCount() > 0 ? cb.getPrimaryClip().getItemAt(0).coerceToText(a) : null;
        if (t != null && Wire.pair(a, t.toString())) { closeScan(); done.paired(); }
        else error("Copie o link em Configurações › Wire no PC e toque de novo.");
    }

    private void typeCode() {
        err.setText("");
        codeRow.setVisibility(VISIBLE);
        codeRow.setAlpha(0);
        codeRow.setScaleX(.96f);
        codeRow.setScaleY(.96f);
        codeRow.animate().alpha(1).scaleX(1).scaleY(1).setDuration(260).start();
        typeBtn.setText("Entrar");
        code.requestFocus();
        a.getSystemService(InputMethodManager.class).showSoftInput(code, 0);
    }

    /// The code alone: the PC is looked for on the home network (away from home only the QR code knows where it is).
    private void find() {
        final String k = code.getText().toString().trim();
        if (k.isEmpty()) return;
        a.getSystemService(InputMethodManager.class).hideSoftInputFromWindow(code.getWindowToken(), 0);
        err.setText("");
        typeBtn.setEnabled(false);
        typeBtn.setText("Procurando o PC na rede de casa…");
        new Thread(() -> {
            final String why = Wire.find(a, k);
            a.runOnUiThread(() -> {
                typeBtn.setEnabled(true);
                typeBtn.setText("Entrar");
                if (why == null) done.paired(); else error(why);
            });
        }).start();
    }

    // ---- The scanning card ----------------------------------------------------------------------------------------
    void openScan() {
        if (card != null) return;
        err.setText("");
        shadeView = new View(a);
        shadeView.setBackgroundColor(0x9e000000);
        shadeView.setOnClickListener(v -> closeScan());
        addView(shadeView, new LayoutParams(-1, -1));

        LinearLayout c = new LinearLayout(a);
        c.setOrientation(LinearLayout.VERTICAL);
        c.setGravity(Gravity.CENTER_HORIZONTAL);
        c.setBackground(Style.round(Style.CARD, Style.LINE, 28, a));
        c.setElevation(dp(24));
        c.setPadding(dp(18), dp(20), dp(18), dp(14));
        c.setClickable(true);
        c.addView(Style.text(a, "Aponte para o QR do PC", 19, Style.INK, 700));
        c.addView(Style.text(a, "Configurações › Wire", 13.5f, Style.MUTE, 400), sized(-1, -2, 2));

        int screen = Math.min(getWidth() > 0 ? getWidth() : a.getResources().getDisplayMetrics().widthPixels, dp(420));
        int side = screen - dp(40) - dp(36);
        FrameLayout square = new FrameLayout(a);
        square.setBackgroundColor(0xff0d0412);
        square.setOutlineProvider(new ViewOutlineProvider() {
            @Override public void getOutline(View v, Outline o) { o.setRoundRect(0, 0, v.getWidth(), v.getHeight(), dp(22)); }
        });
        square.setClipToOutline(true);
        scanner = new Scanner(a, this::scanned);
        square.addView(scanner, new LayoutParams(-1, -1));
        frame = new QrFrame(a);
        square.addView(frame, new LayoutParams(-1, -1));
        LinearLayout.LayoutParams sq = new LinearLayout.LayoutParams(side, side);
        sq.topMargin = dp(16);
        c.addView(square, sq);

        LinearLayout row = new LinearLayout(a);
        row.setOrientation(LinearLayout.HORIZONTAL);
        Button p = Style.ghost(a, "Colar link");
        p.setOnClickListener(v -> paste());
        Button t = Style.ghost(a, "Digitar código");
        t.setOnClickListener(v -> { closeScan(); typeCode(); });
        LinearLayout.LayoutParams half = new LinearLayout.LayoutParams(0, dp(48), 1);
        row.addView(p, half);
        LinearLayout.LayoutParams half2 = new LinearLayout.LayoutParams(0, dp(48), 1);
        half2.leftMargin = dp(10);
        row.addView(t, half2);
        c.addView(row, sized(-1, -2, 14));
        TextView cancel = Style.text(a, "Cancelar", 15, Style.SOFT, 500);
        cancel.setPadding(0, dp(12), 0, dp(6));
        cancel.setOnClickListener(v -> closeScan());
        c.addView(cancel, sized(-1, -2, 2));

        LayoutParams lp = new LayoutParams(screen - dp(40), -2, Gravity.CENTER);
        addView(c, lp);
        card = c;
        // Rises from below with a little spring; the shade fades in.
        shadeView.setAlpha(0);
        shadeView.animate().alpha(1).setDuration(240).start();
        c.setAlpha(0);
        c.setScaleX(.88f);
        c.setScaleY(.88f);
        c.setTranslationY(dp(60));
        c.animate().alpha(1).scaleX(1).scaleY(1).translationY(0).setDuration(420)
            .setInterpolator(new android.view.animation.OvershootInterpolator(1.1f)).start();
        buzz("rise");
        if (a.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) scanner.start();
        else a.requestPermissions(new String[] { Manifest.permission.CAMERA }, 1);
    }

    /// The camera permission answered.
    void camera(boolean allowed) {
        if (allowed && scanner != null) scanner.start();
        else if (!allowed) { closeScan(); error("Sem a câmera: cole o link ou digite o código."); }
    }

    void pause() { if (scanner != null) scanner.stop(); }

    void resume() {
        if (scanner != null && card != null && a.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) scanner.start();
    }

    private void scanned(String text) {
        if (Wire.pair(a, text)) {
            frame.found();
            buzz("success");
            postDelayed(() -> { closeScan(); done.paired(); }, 650);
        } else {
            error("Esse QR não é do Orkestri.");
            postDelayed(() -> { if (scanner != null) { frame.again(); scanner.start(); } }, 1200);
        }
    }

    /// Back closes the card first.
    boolean back() {
        if (card == null) return false;
        closeScan();
        return true;
    }

    void closeScan() {
        if (card == null) return;
        if (scanner != null) scanner.stop();
        scanner = null;
        final View c = card, s = shadeView;
        card = null;
        shadeView = null;
        s.animate().alpha(0).setDuration(200).withEndAction(() -> removeView(s)).start();
        c.animate().alpha(0).scaleX(.92f).scaleY(.92f).translationY(dp(40)).setDuration(220)
            .setInterpolator(new android.view.animation.AccelerateInterpolator()).withEndAction(() -> removeView(c)).start();
    }
}
