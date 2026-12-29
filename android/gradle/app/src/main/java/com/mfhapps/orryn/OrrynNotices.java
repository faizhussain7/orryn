package com.mfhapps.orryn;

import android.annotation.TargetApi;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

final class OrrynNotices {
    private static final String DOWNLOADS = "orryn.downloads";
    private static final String ALERTS = "orryn.alerts";
    private static final String URGENT = "orryn.urgent";
    private static final String QUIET = "orryn.quiet";
    static final String UPDATE = "orryn-update";
    private static final int AMBER = 0xFFE5A446;

    private OrrynNotices() {}

    static boolean post(Context context, JSONObject args) throws JSONException {
        context.getSystemService(NotificationManager.class)
                .notify(args.getString("id").hashCode(), build(context, args));
        return true;
    }

    static Notification build(Context context, JSONObject args) throws JSONException {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel(
                DOWNLOADS, "Downloads and updates", NotificationManager.IMPORTANCE_LOW));
        manager.createNotificationChannel(new NotificationChannel(
                ALERTS, "Alerts and reminders", NotificationManager.IMPORTANCE_DEFAULT));

        boolean progressing = args.has("progress");
        boolean calm = progressing || args.optBoolean("silent");
        String body = args.getString("body");
        Intent launch = new Intent(context, OrrynActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
        Notification.Builder builder =
                new Notification.Builder(context, calm ? DOWNLOADS : ALERTS)
                        .setSmallIcon(R.drawable.ic_stat_orryn)
                        .setColor(AMBER)
                        .setContentTitle(args.getString("title"))
                        .setContentText(body)
                        .setContentIntent(PendingIntent.getActivity(context, 0, launch,
                                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT))
                        .setOnlyAlertOnce(true);
        if (progressing) {
            int percent = args.getInt("progress");
            builder.setOngoing(true).setCategory(Notification.CATEGORY_PROGRESS);
            if (Build.VERSION.SDK_INT >= 36) {
                promote(builder, percent < 0 ? args.optString("chip", "Model") : percent + "%");
                builder.setStyle(bar(percent));
            } else {
                builder.setProgress(100, Math.max(percent, 0), percent < 0);
            }
        } else {
            builder.setStyle(new Notification.BigTextStyle().bigText(body))
                    .setAutoCancel(true);
            String note = args.optString("note");
            if (!note.isEmpty()) {
                builder.setSubText(note);
            }
            if (args.optBoolean("update")) {
                PendingIntent update = PendingIntent.getActivity(context, 3,
                        new Intent(context, OrrynActivity.class)
                                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
                                .putExtra(OrrynUpdates.WANTED, true),
                        PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
                builder.setContentIntent(update).addAction(
                        new Notification.Action.Builder(null, "Update", update).build());
            }
        }
        return builder.build();
    }

    static void confirm(Context context, Intent screen) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel(
                URGENT, "Urgent notifications", NotificationManager.IMPORTANCE_HIGH));
        manager.notify(UPDATE.hashCode(), new Notification.Builder(context, URGENT)
                .setSmallIcon(R.drawable.ic_stat_orryn)
                .setColor(AMBER)
                .setContentTitle("The Orryn update is ready")
                .setContentText("Tap to install it")
                .setContentIntent(PendingIntent.getActivity(context, 4, screen,
                        PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT))
                .setAutoCancel(true)
                .build());
    }

    @TargetApi(36)
    static void promote(Notification.Builder builder, String chip) {
        Bundle live = new Bundle();
        live.putBoolean("android.requestPromotedOngoing", true);
        builder.addExtras(live).setShortCriticalText(chip);
    }

    @TargetApi(36)
    private static Notification.ProgressStyle bar(int percent) {
        Notification.ProgressStyle style = new Notification.ProgressStyle();
        if (percent < 0) {
            return style.setProgressIndeterminate(true);
        }
        return style.addProgressSegment(
                new Notification.ProgressStyle.Segment(100).setColor(AMBER)).setProgress(percent);
    }

    static boolean design(Context context, JSONObject args) throws JSONException {
        boolean urgent = args.optBoolean("urgent");
        boolean silent = args.optBoolean("silent");
        String channel = silent ? QUIET : urgent ? URGENT : ALERTS;
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel(channel,
                silent ? "Silent notifications" : urgent ? "Urgent notifications"
                        : "Alerts and reminders",
                silent ? NotificationManager.IMPORTANCE_LOW
                        : urgent ? NotificationManager.IMPORTANCE_HIGH
                        : NotificationManager.IMPORTANCE_DEFAULT));

        int color = AMBER;
        try {
            color = Color.parseColor(args.optString("color"));
        } catch (IllegalArgumentException | StringIndexOutOfBoundsException unknown) {
            color = AMBER;
        }
        String title = args.getString("title");
        String body = args.getString("body");
        Intent launch = new Intent(context, OrrynActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
        Notification.Builder builder = new Notification.Builder(context, channel)
                .setSmallIcon(R.drawable.ic_stat_orryn)
                .setColor(color)
                .setContentTitle(title)
                .setContentText(body)
                .setContentIntent(PendingIntent.getActivity(context, 0, launch,
                        PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT))
                .setOngoing(args.optBoolean("pinned"))
                .setAutoCancel(!args.optBoolean("pinned"));
        String subtitle = args.optString("subtitle");
        if (!subtitle.isEmpty()) {
            builder.setSubText(subtitle);
        }
        Bitmap picture = load(args.optString("image"));
        Bitmap icon = load(args.optString("icon"));
        if (icon != null || picture != null) {
            builder.setLargeIcon(icon != null ? icon : picture);
        }
        JSONArray lines = args.getJSONArray("lines");
        if (picture != null) {
            StringBuilder summary = new StringBuilder(body);
            for (int at = 0; at < lines.length(); at++) {
                summary.append(summary.length() == 0 ? "" : " · ").append(lines.getString(at));
            }
            builder.setStyle(new Notification.BigPictureStyle()
                    .bigPicture(picture)
                    .bigLargeIcon(icon)
                    .setSummaryText(summary));
        } else if (lines.length() > 0) {
            Notification.InboxStyle list = new Notification.InboxStyle();
            if (!body.isEmpty()) {
                list.addLine(body);
            }
            for (int at = 0; at < lines.length(); at++) {
                list.addLine(lines.getString(at));
            }
            builder.setStyle(list);
        } else {
            builder.setStyle(new Notification.BigTextStyle().bigText(body));
        }
        if (!args.isNull("percent")) {
            builder.setProgress(100, args.getInt("percent"), false);
        }
        long timer = args.optLong("timer");
        if (timer > 0) {
            builder.setWhen(System.currentTimeMillis() + timer * 1000)
                    .setShowWhen(true)
                    .setUsesChronometer(true)
                    .setChronometerCountDown(true);
        }
        JSONArray buttons = args.getJSONArray("buttons");
        for (int at = 0; at < buttons.length(); at++) {
            JSONObject button = buttons.getJSONObject(at);
            Intent open = new Intent(Intent.ACTION_VIEW,
                    Uri.parse(button.getString("link").trim()))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            builder.addAction(new Notification.Action.Builder(null, button.getString("label"),
                    PendingIntent.getActivity(context, 2, open,
                            PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT))
                    .build());
        }
        manager.notify(args.getString("id").hashCode(), builder.build());
        return true;
    }

    private static Bitmap load(String path) {
        if (path.isEmpty()) {
            return null;
        }
        BitmapFactory.Options options = new BitmapFactory.Options();
        options.inJustDecodeBounds = true;
        BitmapFactory.decodeFile(path, options);
        options.inSampleSize = 1;
        while (Math.max(options.outWidth, options.outHeight) / options.inSampleSize > 1280) {
            options.inSampleSize *= 2;
        }
        options.inJustDecodeBounds = false;
        return BitmapFactory.decodeFile(path, options);
    }

    static boolean cancel(Context context, String id) {
        context.getSystemService(NotificationManager.class).cancel(id.hashCode());
        return true;
    }
}
