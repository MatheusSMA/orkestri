package com.orkestri.wire;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.HashMap;
import java.util.Map;

/// While the app is paired and a warning switch is on: asks the PC for its terminals every few seconds and warns when
/// one starts asking (the question's choices as the notification's buttons) or stops working, as the page does when
/// it is open. The page warns by itself while it is in front.
public final class WatchService extends Service {
    private volatile boolean running;
    private PowerManager.WakeLock lock;
    private final Map<String, String> states = new HashMap<>();
    private boolean first = true;

    static boolean flag(Context c, String k) {
        try { return new JSONObject(Wire.prefs(c).getString("flags", "{}")).optBoolean(k, true); } catch (Exception e) { return true; }
    }

    /// Runs or stops it as the pairing and the switches say.
    static void update(Context c) {
        Intent i = new Intent(c, WatchService.class);
        if (Wire.paired(c) && (flag(c, "asks") || flag(c, "done"))) {
            try { c.startForegroundService(i); } catch (Exception ignored) {}
        } else c.stopService(i);
    }

    static int idOf(String term) {
        return 0x100000 | (term.hashCode() & 0xfffff);
    }

    @Override public void onCreate() {
        super.onCreate();
        NotificationManager nm = getSystemService(NotificationManager.class);
        NotificationChannel quiet = new NotificationChannel("watch", "Conexão com o PC", NotificationManager.IMPORTANCE_MIN);
        quiet.setShowBadge(false);
        nm.createNotificationChannel(quiet);
        nm.createNotificationChannel(new NotificationChannel("agents", "Agentes", NotificationManager.IMPORTANCE_HIGH));
        Notification n = new Notification.Builder(this, "watch").setSmallIcon(R.drawable.stat).setContentTitle("Orkestri Wire")
            .setContentText("Avisa quando um agente perguntar ou terminar").setContentIntent(open()).setOngoing(true).build();
        if (Build.VERSION.SDK_INT >= 34) startForeground(1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        else startForeground(1, n);
    }

    @Override public int onStartCommand(Intent i, int flags, int id) {
        if (!running) {
            running = true;
            // ponytail: a partial wake lock and a poll every 4 s cost battery; push (FCM) is the upgrade if it matters.
            lock = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "orkestri:watch");
            lock.acquire();
            new Thread(this::loop).start();
        }
        return START_STICKY;
    }

    @Override public void onDestroy() {
        running = false;
        if (lock != null && lock.isHeld()) lock.release();
        super.onDestroy();
    }

    @Override public IBinder onBind(Intent i) { return null; }

    private PendingIntent open() {
        return PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE);
    }

    private void loop() {
        String base = Wire.prefs(this).getString("base", "");
        while (running) {
            boolean ok = false;
            try {
                if (base == null || base.isEmpty()) base = Wire.reach(this);
                if (base != null) {
                    look(new JSONArray(Wire.get(this, base, "/api/terminals", 4000)));
                    ok = true;
                }
            } catch (Exception e) {
                base = null;
            }
            try { Thread.sleep(ok ? 4000 : 15000); } catch (InterruptedException e) { return; }
        }
    }

    /// Own (owner request 2026-11-27, BUGS #347): warnings only when worth it, said plainly, and none left once stale.
    /// A question: "Claude Code pergunta · Formify", the question, its choices as buttons (not one that takes words).
    /// A finish: only an agent's (not a shell's), only after 20 s of work, with its last line that says something.
    /// A terminal's warning goes when it works again, when its question is answered, and when the app is opened.
    private final Map<String, Long> since = new HashMap<>();
    private static final java.util.regex.Pattern NOISE = java.util.regex.Pattern.compile(
        "(?i)press up to edit|queued messages?|esc to interrupt|\\? for shortcuts|bypass permissions|auto-accept|shift\\+tab|ctrl\\+\\w to |context left|tokens? (used|left)|\\bf\\d+ to view|^\\s*\\d+% |^[\\s\\u2500-\\u257f>›❯⎿└*·✻✶✳✢✽-]*$|^\\s*[✻✶✳✢✽·*]\\s*\\S.*…|^\\s*[✻✶✳✢✽❊*·]\\s+\\S+ed for \\d|^\\s*※|turn off recaps");
    private static final java.util.regex.Pattern WORDS = java.util.regex.Pattern.compile("(?i)^(type something|other|outro|digite|something else)");

    /// The last line of a screen that says something (no status, rule, spinner or prompt), its bullet taken off.
    static String said(JSONArray tail) {
        for (int k = tail == null ? -1 : tail.length() - 1; k >= 0; k--) {
            String l = tail.optString(k, "").trim();
            if (l.isEmpty() || NOISE.matcher(l).find()) continue;
            return l.replaceFirst("^[●⏺•◦⎿└]\\s*", "");
        }
        return "";
    }

    private void look(JSONArray list) throws Exception {
        NotificationManager nm = getSystemService(NotificationManager.class);
        boolean warn = !MainActivity.visible && !first;
        if (MainActivity.visible) for (String id : states.keySet()) nm.cancel(idOf(id));
        long now = System.currentTimeMillis();
        for (int k = 0; k < list.length(); k++) {
            JSONObject t = list.getJSONObject(k);
            String id = t.optString("id"), state = t.optString("state"), name = t.isNull("name") ? "" : t.optString("name");
            if (name.isEmpty()) name = "Terminal";
            String where = t.isNull("workspace") ? "" : t.optString("workspace");
            String title = name + (where.isEmpty() ? "" : " · " + where);
            String was = states.put(id, state);
            if ("working".equals(state) && !"working".equals(was)) {
                since.put(id, now);
                nm.cancel(idOf(id));
            }
            if ("ask".equals(was) && !"ask".equals(state)) nm.cancel(idOf(id));
            if (!warn || was == null) continue;
            if ("ask".equals(state) && !"ask".equals(was) && flag(this, "asks")) {
                String q = t.isNull("question") ? "" : t.optString("question").trim();
                Notification.Builder b = notice(name + " pergunta", where, q.isEmpty() ? "Precisa da sua resposta. Toque para abrir." : q);
                JSONArray choices = t.optJSONArray("choices");
                int shown = 0;
                for (int c = 0; choices != null && c < choices.length() && shown < 3; c++) {
                    if (WORDS.matcher(choices.getString(c)).find()) continue;
                    Intent pick = new Intent(this, ChoiceReceiver.class).putExtra("id", id).putExtra("pick", c);
                    PendingIntent pi = PendingIntent.getBroadcast(this, idOf(id) * 8 + c, pick, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
                    b.addAction(new Notification.Action.Builder(null, choices.getString(c), pi).build());
                    shown++;
                }
                nm.notify(idOf(id), b.build());
            } else if ("working".equals(was) && !"working".equals(state) && !"ask".equals(state) && flag(this, "done")
                && !"shell".equals(t.optString("agent")) && now - since.getOrDefault(id, now) >= 20_000) {
                long secs = (now - since.getOrDefault(id, now)) / 1000;
                String took = secs >= 60 ? (secs / 60) + " min" : secs + " s";
                String last = said(t.optJSONArray("tail"));
                nm.notify(idOf(id), notice(name + " terminou", where, (last.isEmpty() ? "Pronto para a próxima." : last) + "  (" + took + ")").build());
            }
        }
        first = false;
    }

    private Notification.Builder notice(String title, String where, String body) {
        Notification.Builder b = new Notification.Builder(this, "agents").setSmallIcon(R.drawable.stat).setContentTitle(title).setContentText(body)
            .setStyle(new Notification.BigTextStyle().bigText(body)).setColor(Style.PINK).setContentIntent(open()).setAutoCancel(true)
            .setGroup("agents").setTimeoutAfter(6 * 60 * 60 * 1000L);
        if (!where.isEmpty()) b.setSubText(where);
        return b;
    }
}
