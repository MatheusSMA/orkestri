package com.orkestri.wire;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.Uri;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/// The pairing (the PC's public address, its home one and the access code, from the QR code) and the HTTP calls to it.
final class Wire {
    private Wire() {}

    static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences("wire", Context.MODE_PRIVATE);
    }

    static boolean paired(Context c) {
        return !prefs(c).getString("code", "").isEmpty();
    }

    /// Reads a QR code's (or a pasted link's) address: `https://x.trycloudflare.com/?k=CODE&lan=192.168.0.5:7787`.
    /// False when it is not an Orkestri pairing.
    static boolean pair(Context c, String text) {
        if (text == null) return false;
        Uri u = Uri.parse(text.trim());
        String k = u.getQueryParameter("k");
        if (k == null || k.isEmpty() || u.getScheme() == null || u.getHost() == null) return false;
        if (!u.getScheme().equals("http") && !u.getScheme().equals("https")) return false;
        String base = u.getScheme() + "://" + u.getHost() + (u.getPort() > 0 ? ":" + u.getPort() : "");
        String lan = u.getQueryParameter("lan");
        // A QR of the home address alone (no tunnel): it is the home one.
        if (lan == null && u.getScheme().equals("http")) lan = u.getHost() + (u.getPort() > 0 ? ":" + u.getPort() : "");
        prefs(c).edit().putString("code", k.toUpperCase()).putString("public", base).putString("lan", lan == null ? "" : lan)
            .putString("base", "").apply();
        return true;
    }

    /// The code typed alone: asks every address of the home network (its /24) on Wire's port for it, at once. Null once
    /// paired, else why not.
    static String find(Context c, String code) {
        java.net.Inet4Address own = null;
        try {
            android.net.ConnectivityManager cm = c.getSystemService(android.net.ConnectivityManager.class);
            android.net.LinkProperties lp = cm.getLinkProperties(cm.getActiveNetwork());
            for (android.net.LinkAddress la : lp.getLinkAddresses())
                if (la.getAddress() instanceof java.net.Inet4Address && !la.getAddress().isLoopbackAddress()) own = (java.net.Inet4Address) la.getAddress();
        } catch (Exception ignored) {
        }
        if (own == null) return "O celular não está em nenhuma rede.";
        final byte[] ip = own.getAddress();
        final String k = code.trim().toUpperCase();
        final java.util.concurrent.atomic.AtomicReference<String> hit = new java.util.concurrent.atomic.AtomicReference<>();
        final java.util.concurrent.atomic.AtomicBoolean wrong = new java.util.concurrent.atomic.AtomicBoolean();
        java.util.concurrent.ExecutorService pool = java.util.concurrent.Executors.newFixedThreadPool(64);
        for (int i = 1; i < 255; i++) {
            final String host = (ip[0] & 255) + "." + (ip[1] & 255) + "." + (ip[2] & 255) + "." + i;
            pool.execute(() -> {
                if (hit.get() != null) return;
                try (java.net.Socket s = new java.net.Socket()) {
                    s.connect(new java.net.InetSocketAddress(host, PORT), 400);
                } catch (Exception e) {
                    return;
                }
                String base = "http://" + host + ":" + PORT;
                try {
                    HttpURLConnection h = (HttpURLConnection) new URL(base + "/api/ping?k=" + Uri.encode(k)).openConnection();
                    h.setConnectTimeout(1500);
                    h.setReadTimeout(3000);
                    int status = h.getResponseCode();
                    if (status == 200) {
                        try (InputStream in = h.getInputStream()) {
                            ByteArrayOutputStream out = new ByteArrayOutputStream();
                            byte[] buf = new byte[4096];
                            for (int n; (n = in.read(buf)) > 0; ) out.write(buf, 0, n);
                            String pub = new JSONObject(out.toString("UTF-8")).optString("public", "");
                            if (hit.compareAndSet(null, base))
                                prefs(c).edit().putString("code", k).putString("public", "null".equals(pub) ? "" : pub)
                                    .putString("lan", host + ":" + PORT).putString("base", base).apply();
                        }
                    } else if (status == 401) wrong.set(true);
                    h.disconnect();
                } catch (Exception ignored) {
                }
            });
        }
        pool.shutdown();
        try { pool.awaitTermination(12, java.util.concurrent.TimeUnit.SECONDS); } catch (InterruptedException ignored) {}
        if (hit.get() != null) return null;
        if (wrong.get()) return "Código errado.";
        return "Não achei o PC na rede de casa. Fora de casa, leia o QR.";
    }

    static final int PORT = 7787;

    static void forget(Context c) {
        prefs(c).edit().remove("code").remove("public").remove("lan").remove("base").apply();
    }

    /// The address that answers now: the home one first (fast, no internet), else the public one. Learns the tunnel's
    /// new address from the PC while home (it changes when Orkestri restarts). Null when neither answers.
    static String reach(Context c) {
        SharedPreferences p = prefs(c);
        String lan = p.getString("lan", ""), pub = p.getString("public", "");
        String[] tries = lan.isEmpty() ? new String[] { pub } : new String[] { "http://" + lan, pub };
        for (String base : tries) {
            if (base.isEmpty()) continue;
            try {
                JSONObject r = new JSONObject(get(c, base, "/api/ping", 2500));
                String now = r.optString("public", "");
                if (!now.isEmpty() && !now.equals(pub)) p.edit().putString("public", now).apply();
                p.edit().putString("base", base).apply();
                return base;
            } catch (Exception e) {
                // It answers, the code is old: the page shows its pairing screen.
                if ("HTTP 401".equals(e.getMessage())) return base;
            }
        }
        return null;
    }

    static String get(Context c, String base, String path, int timeout) throws Exception {
        return call(c, base, path, null, timeout);
    }

    static String post(Context c, String base, String path, String json) throws Exception {
        return call(c, base, path, json, 8000);
    }

    private static String call(Context c, String base, String path, String json, int timeout) throws Exception {
        HttpURLConnection h = (HttpURLConnection) new URL(base + path).openConnection();
        try {
            h.setConnectTimeout(timeout);
            h.setReadTimeout(timeout * 2);
            // Own (BUGS #366): the device's own token, the cookie the page was given (the code alone no longer reads).
            String jar = android.webkit.CookieManager.getInstance().getCookie(base);
            h.setRequestProperty("Cookie", jar != null ? jar : "ork_wire=" + prefs(c).getString("code", ""));
            if (json != null) {
                h.setRequestMethod("POST");
                h.setDoOutput(true);
                h.setRequestProperty("Content-Type", "application/json");
                try (OutputStream o = h.getOutputStream()) {
                    o.write(json.getBytes("UTF-8"));
                }
            }
            if (h.getResponseCode() != 200) throw new Exception("HTTP " + h.getResponseCode());
            try (InputStream in = h.getInputStream()) {
                ByteArrayOutputStream out = new ByteArrayOutputStream();
                byte[] buf = new byte[8192];
                for (int n; (n = in.read(buf)) > 0; ) out.write(buf, 0, n);
                return out.toString("UTF-8");
            }
        } finally {
            h.disconnect();
        }
    }
}
