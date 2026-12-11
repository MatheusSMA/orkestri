package com.orkestri.wire;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.media.AudioFormat;
import android.media.AudioRecord;
import android.media.MediaRecorder;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.provider.MediaStore;
import android.util.Base64;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.webkit.JavascriptInterface;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.json.JSONArray;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;

/// Orkestri Wire: the page the PC serves (wire.html, the same one a phone browser gets) in a WebView, with what a
/// browser page cannot do itself: read the QR code, record the microphone over the home network's plain http, vibrate,
/// and warn about agents while the app is closed (WatchService).
public final class MainActivity extends Activity {
    static volatile boolean visible;

    private FrameLayout root;
    private WebView web;
    private Pair pair;
    private volatile String base = "", host = "";
    private ValueCallback<Uri[]> chooser;
    private Uri shot;
    private long reached;
    /// The PC stopped answering (the wait screen shows): coming to the front looks again.
    private boolean lost;

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        getWindow().setStatusBarColor(Style.BG);
        getWindow().setNavigationBarColor(Style.BG);
        root = new FrameLayout(this);
        root.setBackgroundColor(Style.BG);
        root.setFitsSystemWindows(true);
        setContentView(root);
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED)
            requestPermissions(new String[] { Manifest.permission.POST_NOTIFICATIONS }, 3);
        getSystemService(ConnectivityManager.class).registerDefaultNetworkCallback(new ConnectivityManager.NetworkCallback() {
            // Left home or came back: the other address may be the one that answers now.
            @Override public void onAvailable(Network n) {
                if (Wire.paired(MainActivity.this) && !base.isEmpty() && System.currentTimeMillis() - reached > 3000)
                    runOnUiThread(() -> connect(true));
            }
        });
        if (!shared(getIntent())) { if (Wire.paired(this)) connect(false); else showPair(false); }
    }

    @Override protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        shared(i);
    }

    /// A link shared to the app: pairs with it when it is an Orkestri QR code's.
    private boolean shared(Intent i) {
        if (i == null || !Intent.ACTION_SEND.equals(i.getAction()) || !Wire.pair(this, i.getStringExtra(Intent.EXTRA_TEXT))) return false;
        connect(false);
        return true;
    }

    @Override protected void onResume() {
        super.onResume();
        visible = true;
        if (web != null) web.onResume();
        if (pair != null) pair.resume();
        // Own (BUGS #538): back in front after a network change while away: the address that answers now.
        if (Wire.paired(this) && (lost || (web != null && web.getParent() != null)) && System.currentTimeMillis() - reached > 3000) connect(true);
    }

    @Override protected void onPause() {
        visible = false;
        if (pair != null) pair.pause();
        super.onPause();
    }

    private boolean can(String perm) {
        return checkSelfPermission(perm) == PackageManager.PERMISSION_GRANTED;
    }

    // ---- Pairing (Pair: the QR code, a pasted link or the code) -----------------------------------------------------
    /// The pairing screen; `scan` opens the camera's card at once (the page's "Ler QR code").
    private void showPair(boolean scan) {
        lost = false;
        clear();
        pair = new Pair(this, () -> connect(false));
        root.addView(pair, new FrameLayout.LayoutParams(-1, -1));
        if (scan) pair.post(pair::openScan);
    }

    @Override public void onRequestPermissionsResult(int code, String[] perms, int[] res) {
        if (code == 1 && pair != null) pair.camera(res.length > 0 && res[0] == PackageManager.PERMISSION_GRANTED);
    }

    // ---- The page ---------------------------------------------------------------------------------------------------
    /// Finds the address that answers (home first) and opens the page there; `quiet` keeps the page as it is when the
    /// address did not change (a network change).
    private void connect(boolean quiet) {
        reached = System.currentTimeMillis();
        root.removeCallbacks(retry);
        if (!quiet) showWait("Procurando o PC…", true);
        new Thread(() -> {
            final String found = Wire.reach(this);
            runOnUiThread(() -> {
                // Own (owner report 2026-12-09, BUGS #538: from 5G to Wi-Fi it never came back): nothing answered, so it
                // tries again by itself every 5 s while the app is in front (and again each time it comes to the front).
                if (found == null) {
                    // Own (BUGS #545): with why each address failed; the retries keep it current.
                    if (!quiet || (pair != null && pair.getParent() != null))
                        showWait("O PC não respondeu. Tentando de novo… (o Orkestri está aberto com o Wire ligado?)\n\n" + Wire.why, false);
                    if (!quiet) lost = true;
                    if (visible) root.postDelayed(retry, 5000);
                    return;
                }
                // The same address answers: the page keeps going, unless it is not the one shown (the wait screen).
                if (quiet && found.equals(base) && web != null && web.getParent() != null) return;
                load(found);
            });
        }).start();
    }

    private final Runnable retry = () -> { if (visible && Wire.paired(this)) connect(true); };

    @SuppressLint({ "SetJavaScriptEnabled", "JavascriptInterface" })
    private void load(String to) {
        base = to;
        lost = false;
        host = Uri.parse(to).getHost();
        if (web == null) {
            web = new WebView(this);
            web.setBackgroundColor(Style.BG);
            WebSettings s = web.getSettings();
            s.setJavaScriptEnabled(true);
            s.setDomStorageEnabled(true);
            s.setMediaPlaybackRequiresUserGesture(false);
            s.setAllowFileAccess(false);
            // Own (BUGS #352): the page zooms its canvas itself; the WebView's own zoom never takes a pinch.
            s.setSupportZoom(false);
            s.setBuiltInZoomControls(false);
            web.addJavascriptInterface(new Bridge(), "OrkestriApp");
            web.setWebViewClient(new WebViewClient() {
                @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                    if (host.equals(r.getUrl().getHost())) return false;
                    try { startActivity(new Intent(Intent.ACTION_VIEW, r.getUrl())); } catch (Exception ignored) {}
                    return true;
                }
                @Override public void onPageFinished(WebView v, String url) {
                    Wire.keepToken(MainActivity.this, url);
                }
                @Override public void onReceivedError(WebView v, WebResourceRequest r, WebResourceError e) {
                    if (r.isForMainFrame()) {
                        showWait("O PC não respondeu. Tentando de novo… (o Orkestri está aberto com o Wire ligado?)\n\n" + host + ": " + e.getDescription(), false);
                        lost = true;
                        if (visible) root.postDelayed(retry, 5000);
                    }
                }
            });
            web.setWebChromeClient(new WebChromeClient() {
                @Override public boolean onShowFileChooser(WebView v, ValueCallback<Uri[]> cb, FileChooserParams p) {
                    return choose(cb, p);
                }
            });
        }
        clear();
        root.addView(web, new FrameLayout.LayoutParams(-1, -1));
        Wire.giveToken(this, to);
        web.loadUrl(to + "/?k=" + Uri.encode(Wire.prefs(this).getString("code", "")) + "&d=" + Uri.encode(Wire.client(this)));
        WatchService.update(this);
    }

    /// Looking for the PC, or it did not answer: the pairing screen saying so, with its ways to try again.
    private void showWait(String msg, boolean busy) {
        if (pair == null || pair.getParent() == null) {
            clear();
            pair = new Pair(this, () -> connect(false));
            root.addView(pair, new FrameLayout.LayoutParams(-1, -1));
        }
        pair.status(msg, busy);
    }

    /// Takes every screen off (the WebView is kept, with its page, for the next load).
    private void clear() {
        root.removeCallbacks(retry);
        if (pair != null) pair.closeScan();
        root.removeAllViews();
        pair = null;
    }

    @Override public void onBackPressed() {
        if (web != null && web.getParent() != null) {
            web.evaluateJavascript("window.wireBack ? wireBack() : false", r -> { if (!"true".equals(r)) moveTaskToBack(true); });
            return;
        }
        if (pair != null && pair.back()) return;
        super.onBackPressed();
    }

    // ---- Files: the page's photo, gallery and file pickers ----------------------------------------------------------
    private boolean choose(ValueCallback<Uri[]> cb, WebChromeClient.FileChooserParams p) {
        if (chooser != null) chooser.onReceiveValue(null);
        chooser = cb;
        shot = null;
        String[] types = p.getAcceptTypes();
        String type = types != null && types.length > 0 && !types[0].isEmpty() ? types[0] : "*/*";
        Intent i;
        if (p.isCaptureEnabled() && type.startsWith("image")) {
            // The camera app refuses an app that has the camera permission but was not given it.
            if (!can(Manifest.permission.CAMERA)) { requestPermissions(new String[] { Manifest.permission.CAMERA }, 2); cb.onReceiveValue(null); chooser = null; return true; }
            shot = Shots.uri(new File(Shots.dir(this), "foto-" + System.currentTimeMillis() + ".jpg"));
            i = new Intent(MediaStore.ACTION_IMAGE_CAPTURE).putExtra(MediaStore.EXTRA_OUTPUT, shot)
                .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION | Intent.FLAG_GRANT_READ_URI_PERMISSION);
        } else {
            i = new Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType(type);
            if (p.getMode() == WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE) i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        }
        try { startActivityForResult(i, 2); } catch (Exception e) { cb.onReceiveValue(null); chooser = null; }
        return true;
    }

    @Override protected void onActivityResult(int code, int result, Intent data) {
        if (code != 2 || chooser == null) return;
        Uri[] out = null;
        if (result == RESULT_OK) {
            if (shot != null) out = new Uri[] { shot };
            else if (data != null && data.getClipData() != null) {
                out = new Uri[data.getClipData().getItemCount()];
                for (int k = 0; k < out.length; k++) out[k] = data.getClipData().getItemAt(k).getUri();
            } else if (data != null && data.getData() != null) out = new Uri[] { data.getData() };
        }
        chooser.onReceiveValue(out);
        chooser = null;
    }

    // ---- What the page asks the app (window.OrkestriApp) -----------------------------------------------------------
    private volatile AudioRecord rec;
    private Thread recThread;
    private ByteArrayOutputStream pcm;

    final class Bridge {
        @JavascriptInterface public void vibrate(String pattern) {
            try {
                long[] p;
                if (pattern.trim().startsWith("[")) {
                    JSONArray a = new JSONArray(pattern);
                    p = new long[a.length() + 1];
                    for (int k = 0; k < a.length(); k++) p[k + 1] = a.getLong(k);
                } else p = new long[] { 0, Long.parseLong(pattern.trim()) };
                getSystemService(Vibrator.class).vibrate(VibrationEffect.createWaveform(p, -1));
            } catch (Exception ignored) {
            }
        }

        /// The page's switches (avisos, vibrar): the warnings the app gives while closed follow them.
        @JavascriptInterface public void flags(String json) {
            Wire.prefs(MainActivity.this).edit().putString("flags", json).apply();
            runOnUiThread(() -> WatchService.update(MainActivity.this));
        }

        /// A touch felt by name (Haptics): tick, click, heavy, drop, connect, snap, success, error, delete, rise, send, alert, lift.
        @JavascriptInterface public void haptic(String name) {
            Haptics.play(MainActivity.this, name == null ? "" : name);
        }

        @JavascriptInterface public void scan() {
            runOnUiThread(() -> showPair(true));
        }

        @JavascriptInterface public void forget() {
            Wire.forget(MainActivity.this);
            runOnUiThread(() -> { WatchService.update(MainActivity.this); showPair(false); });
        }

        /// Starts recording (16 kHz mono, as the PC's dictation hears it); false while the microphone is not allowed.
        @SuppressLint("MissingPermission")
        @JavascriptInterface public boolean recStart() {
            if (!can(Manifest.permission.RECORD_AUDIO)) {
                runOnUiThread(() -> requestPermissions(new String[] { Manifest.permission.RECORD_AUDIO }, 4));
                return false;
            }
            if (rec != null) return true;
            int min = AudioRecord.getMinBufferSize(16000, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT);
            final AudioRecord r = new AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, 16000, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, Math.max(min, 32000));
            if (r.getState() != AudioRecord.STATE_INITIALIZED) { r.release(); return false; }
            rec = r;
            pcm = new ByteArrayOutputStream();
            r.startRecording();
            final ByteArrayOutputStream into = pcm;
            recThread = new Thread(() -> {
                byte[] buf = new byte[4096];
                // At most 5 minutes (about 10 MB).
                while (rec == r && into.size() < 16000 * 2 * 300) {
                    int n = r.read(buf, 0, buf.length);
                    if (n > 0) into.write(buf, 0, n);
                }
            });
            recThread.start();
            return true;
        }

        /// Stops and hands the page the recording as a WAV (`wireAudio(base64)`).
        @JavascriptInterface public void recStop() {
            final AudioRecord r = rec;
            if (r == null) return;
            rec = null;
            try { recThread.join(1000); } catch (InterruptedException ignored) {}
            r.stop();
            r.release();
            byte[] data = pcm.toByteArray();
            ByteBuffer h = ByteBuffer.allocate(44 + data.length).order(ByteOrder.LITTLE_ENDIAN);
            h.put("RIFF".getBytes()).putInt(36 + data.length).put("WAVEfmt ".getBytes()).putInt(16).putShort((short) 1).putShort((short) 1)
                .putInt(16000).putInt(32000).putShort((short) 2).putShort((short) 16).put("data".getBytes()).putInt(data.length).put(data);
            final String b64 = Base64.encodeToString(h.array(), Base64.NO_WRAP);
            runOnUiThread(() -> web.evaluateJavascript("window.wireAudio && wireAudio('" + b64 + "')", null));
        }
    }
}
