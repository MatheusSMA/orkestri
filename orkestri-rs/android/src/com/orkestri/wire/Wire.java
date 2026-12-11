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

    /// Own (BUGS #444): this app's own id, made once and kept: the PC knows it as the same device whichever of its
    /// addresses (home or tunnel) the app reaches, so switching networks does not use up its two devices.
    static String client(Context c) {
        SharedPreferences p = prefs(c);
        String id = p.getString("client", "");
        if (id.isEmpty()) {
            id = java.util.UUID.randomUUID().toString();
            p.edit().putString("client", id).apply();
        }
        return id;
    }

    static void forget(Context c) {
        prefs(c).edit().remove("code").remove("public").remove("lan").remove("overlay").remove("base").remove("token").remove("beacon").apply();
    }

    /// A text field of the PC's answer; "" when it is null (optString gives "null" then).
    private static String text(JSONObject r, String k) {
        return r.isNull(k) ? "" : r.optString(k, "");
    }

    /// Own (owner checklist 2026-12-10, BUGS #545: a friend on Claro's 5G never reached the PC): why each address did not
    /// answer the last time `reach` ran, shown on the wait screen. Empty when one answered.
    static volatile String why = "";

    /// An error in words: a name the network's DNS does not find, no answer, refused, TLS, or the HTTP status.
    static String cause(Exception e) {
        if (e instanceof java.net.UnknownHostException) return "o DNS da rede não acha o nome";
        if (e instanceof java.net.SocketTimeoutException) return "sem resposta";
        if (e instanceof java.net.ConnectException) return "recusou";
        if (e instanceof javax.net.ssl.SSLException) return "erro de TLS";
        String m = e.getMessage();
        return m != null && m.startsWith("HTTP ") ? m : e.getClass().getSimpleName();
    }

    /// The address that answers now: the home one first (fast, no internet), the last one that did, the public one, then
    /// the PC's overlay network's (NetBird, owner request 2026-12-09, BUGS #538: for when the phone has it on). Learns the
    /// tunnel's new address and the overlay's from the PC. Null when none answers.
    static String reach(Context c) {
        SharedPreferences p = prefs(c);
        String lan = p.getString("lan", ""), pub = p.getString("public", ""), over = p.getString("overlay", ""), last = p.getString("base", "");
        java.util.LinkedHashSet<String> tries = new java.util.LinkedHashSet<>();
        if (!lan.isEmpty()) tries.add("http://" + lan);
        if (!last.isEmpty()) tries.add(last);
        if (!pub.isEmpty() && !"null".equals(pub)) tries.add(pub);
        if (!over.isEmpty()) tries.add("http://" + over);
        StringBuilder log = new StringBuilder();
        boolean dns = false;
        for (String base : tries) {
            try {
                JSONObject r = new JSONObject(get(c, base, "/api/ping", 2500));
                String now = text(r, "public"), overlay = text(r, "overlay");
                SharedPreferences.Editor e = p.edit().putString("base", base);
                if (!now.isEmpty()) e.putString("public", now);
                if (!overlay.isEmpty()) e.putString("overlay", overlay);
                // Own (BUGS #551): the PC's beacon key, given to a paired device; it outlives a new code.
                String key = text(r, "beacon");
                if (!key.isEmpty()) e.putString("beacon", key);
                e.apply();
                why = "";
                return base;
            } catch (Exception e) {
                // It answers, the code is old: the page shows its pairing screen.
                if ("HTTP 401".equals(e.getMessage())) { why = ""; return base; }
                log.append(Uri.parse(base).getHost()).append(": ").append(cause(e)).append('\n');
                dns |= e instanceof java.net.UnknownHostException;
            }
        }
        // Own (owner request 2026-11-29, BUGS #417): away from home after the PC restarted, its new address is on ntfy.sh,
        // sealed with the access code (wire.rs `beacon`).
        String found = null;
        try {
            // Own (BUGS #551): the beacon key first (a code changed since does not lose the PC), then the code.
            String key = p.getString("beacon", "");
            if (!key.isEmpty()) found = beacon(key);
            if (found == null) found = beacon(p.getString("code", ""));
        } catch (Exception e) {
            log.append("ntfy.sh: ").append(cause(e)).append('\n');
            dns |= e instanceof java.net.UnknownHostException;
        }
        if (found != null && !found.equals(pub)) {
            boolean answered;
            try {
                get(c, found, "/api/ping", 4000);
                answered = true;
            } catch (Exception e) {
                answered = "HTTP 401".equals(e.getMessage());
                if (!answered) log.append(Uri.parse(found).getHost()).append(": ").append(cause(e)).append('\n');
                dns |= e instanceof java.net.UnknownHostException;
            }
            if (answered) {
                p.edit().putString("public", found).putString("base", found).apply();
                why = "";
                return found;
            }
        }
        why = log + (dns ? "Se for o DNS da operadora: Configurações do Android › Conexões › DNS privado › dns.google." : "");
        return null;
    }

    /// The newest address the PC posted for this code, or null (none yet). Topic and key as wire.rs `beacon_topic` and
    /// `seal`. Throws when ntfy.sh does not answer.
    static String beacon(String code) throws Exception {
        if (code.isEmpty()) return null;
        java.security.MessageDigest sha = java.security.MessageDigest.getInstance("SHA-256");
        StringBuilder topic = new StringBuilder("orkestri-wire-");
        byte[] t = sha.digest(("orkestri-wire-topic:" + code.toUpperCase()).getBytes("UTF-8"));
        for (int i = 0; i < 16; i++) topic.append(String.format("%02x", t[i] & 255));
        byte[] key = sha.digest(("orkestri-wire-key:" + code.toUpperCase()).getBytes("UTF-8"));
        HttpURLConnection h = (HttpURLConnection) new URL("https://ntfy.sh/" + topic + "/json?poll=1&since=all").openConnection();
        h.setConnectTimeout(5000);
        h.setReadTimeout(8000);
        String last = null;
        try (java.io.BufferedReader r = new java.io.BufferedReader(new java.io.InputStreamReader(h.getInputStream(), "UTF-8"))) {
            for (String line; (line = r.readLine()) != null; ) {
                JSONObject m = new JSONObject(line);
                if ("message".equals(m.optString("event"))) last = m.optString("message", null);
            }
        } finally {
            h.disconnect();
        }
        if (last == null) return null;
        try {
            byte[] sealed = android.util.Base64.decode(last, android.util.Base64.DEFAULT);
            javax.crypto.Cipher aes = javax.crypto.Cipher.getInstance("AES/GCM/NoPadding");
            aes.init(javax.crypto.Cipher.DECRYPT_MODE, new javax.crypto.spec.SecretKeySpec(key, "AES"), new javax.crypto.spec.GCMParameterSpec(128, sealed, 0, 12));
            String address = new String(aes.doFinal(sealed, 12, sealed.length - 12), "UTF-8");
            return address.startsWith("https://") ? address : null;
        } catch (Exception e) {
            return null;
        }
    }

    /// Own (owner request 2026-12-11, BUGS #551: "uma vez conectado nao perde o codigo nem desconecta"): the device's
    /// token the PC gave the page (cookie `ork_dev`), kept by the app and given to each new address of the PC, so a new
    /// tunnel address or a new access code does not make it pair again.
    static void keepToken(Context c, String url) {
        String jar = android.webkit.CookieManager.getInstance().getCookie(url);
        if (jar == null) return;
        for (String kv : jar.split(";")) {
            kv = kv.trim();
            if (kv.startsWith("ork_dev=") && kv.length() > 8) {
                prefs(c).edit().putString("token", kv.substring(8)).apply();
                return;
            }
        }
    }

    static void giveToken(Context c, String base) {
        String token = prefs(c).getString("token", "");
        if (token.isEmpty()) return;
        android.webkit.CookieManager m = android.webkit.CookieManager.getInstance();
        m.setCookie(base, "ork_dev=" + token + "; Max-Age=31536000; Path=/; HttpOnly");
        m.flush();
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
            // Own (BUGS #551): the device's token, kept by the app, lets it in at any address of the PC.
            String token = prefs(c).getString("token", "");
            h.setRequestProperty("Cookie", !token.isEmpty() ? "ork_dev=" + token + "; ork_wire=" + prefs(c).getString("code", "") : jar != null ? jar : "ork_wire=" + prefs(c).getString("code", ""));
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
