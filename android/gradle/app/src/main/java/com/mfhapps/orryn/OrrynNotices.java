package com.mfhapps.orryn;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;

import org.json.JSONException;
import org.json.JSONObject;

final class OrrynNotices {
    private static final String DOWNLOADS = "orryn.downloads";
    private static final String ALERTS = "orryn.alerts";
    private static final int AMBER = 0xFFE5A446;

    private OrrynNotices() {}

    static boolean post(Context context, JSONObject args) throws JSONException {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel(
                DOWNLOADS, "Model downloads", NotificationManager.IMPORTANCE_LOW));
        manager.createNotificationChannel(new NotificationChannel(
                ALERTS, "Alerts and reminders", NotificationManager.IMPORTANCE_DEFAULT));

        boolean progressing = args.has("progress");
        String body = args.getString("body");
        Intent launch = new Intent(context, OrrynActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
        Notification.Builder builder =
                new Notification.Builder(context, progressing ? DOWNLOADS : ALERTS)
                        .setSmallIcon(R.drawable.ic_stat_orryn)
                        .setColor(AMBER)
                        .setContentTitle(args.getString("title"))
                        .setContentText(body)
                        .setContentIntent(PendingIntent.getActivity(context, 0, launch,
                                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT))
                        .setOnlyAlertOnce(true);
        if (progressing) {
            int percent = args.getInt("progress");
            builder.setProgress(100, Math.max(percent, 0), percent < 0)
                    .setOngoing(true)
                    .setCategory(Notification.CATEGORY_PROGRESS);
        } else {
            builder.setStyle(new Notification.BigTextStyle().bigText(body))
                    .setAutoCancel(true);
        }
        manager.notify(args.getString("id").hashCode(), builder.build());
        return true;
    }

    static boolean cancel(Context context, String id) {
        context.getSystemService(NotificationManager.class).cancel(id.hashCode());
        return true;
    }
}
