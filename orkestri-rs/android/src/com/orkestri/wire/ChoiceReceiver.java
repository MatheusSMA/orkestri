package com.orkestri.wire;

import android.app.NotificationManager;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

import org.json.JSONObject;

/// A choice tapped on a question's notification: answered on the PC as the page's choice button does (`/api/choose`).
public final class ChoiceReceiver extends BroadcastReceiver {
    @Override public void onReceive(final Context c, Intent i) {
        final String id = i.getStringExtra("id");
        final int pick = i.getIntExtra("pick", -1);
        final PendingResult done = goAsync();
        new Thread(() -> {
            try {
                String body = new JSONObject().put("id", id).put("pick", pick).toString();
                String base = Wire.prefs(c).getString("base", "");
                try {
                    Wire.post(c, base, "/api/choose", body);
                } catch (Exception e) {
                    base = Wire.reach(c);
                    if (base != null) Wire.post(c, base, "/api/choose", body);
                }
            } catch (Exception ignored) {
            } finally {
                c.getSystemService(NotificationManager.class).cancel(WatchService.idOf(id));
                done.finish();
            }
        }).start();
    }
}
