package com.mfhapps.orryn;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;

import org.json.JSONObject;

public final class OrrynReplyService extends Service {
    private static final String CHANNEL = "orryn.replies";
    private static final String QUESTIONS = "orryn.approvals";
    private static final String STOP = "com.mfhapps.orryn.STOP_REPLY";
    private static final String ALLOW = "com.mfhapps.orryn.ALLOW_STEP";
    private static final String SKIP = "com.mfhapps.orryn.SKIP_STEP";
    private static final String EXTRA_TOKEN = "token";
    private static final int AMBER = 0xFFE5A446;
    private static final int ID = 0x0512;
    private static final int QUESTION_ID = 0x0513;
    private static final long LONGEST_REPLY_MS = 20 * 60 * 1000L;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    private static boolean wanted;
    private static OrrynReplyService running;
    private static JSONObject view = new JSONObject();
    private static String asked = "";

    private PowerManager.WakeLock lock;

    private static native void nativeStop();

    private static native void nativeAnswer(String token, boolean yes);

    static void begin(Context context) {
        MAIN.post(() -> {
            wanted = true;
            view = new JSONObject();
            try {
                context.startForegroundService(new Intent(context, OrrynReplyService.class));
            } catch (RuntimeException refused) {
                wanted = false;
            }
        });
    }

    static void update(JSONObject now) {
        MAIN.post(() -> {
            if (!wanted) {
                return;
            }
            view = now;
            if (running != null) {
                running.show();
            }
        });
    }

    static void end() {
        MAIN.post(() -> {
            wanted = false;
            if (running != null) {
                running.finish();
            }
        });
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? null : intent.getAction();
        if (STOP.equals(action)) {
            wanted = false;
            nativeStop();
        } else if (ALLOW.equals(action) || SKIP.equals(action)) {
            String token = intent.getStringExtra(EXTRA_TOKEN);
            manager().cancel(QUESTION_ID);
            if (token != null) {
                nativeAnswer(token, ALLOW.equals(action));
            }
        }
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(ID, notice(), ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        } else {
            startForeground(ID, notice());
        }
        running = this;
        if (!wanted) {
            finish();
        } else if (lock == null) {
            lock = getSystemService(PowerManager.class)
                    .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "orryn:reply");
            lock.setReferenceCounted(false);
            lock.acquire(LONGEST_REPLY_MS);
        }
        return START_NOT_STICKY;
    }

    private NotificationManager manager() {
        return getSystemService(NotificationManager.class);
    }

    private PendingIntent openApp() {
        return PendingIntent.getActivity(this, 0,
                new Intent(this, OrrynActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    private PendingIntent act(String action, String token) {
        Intent intent = new Intent(this, OrrynReplyService.class).setAction(action);
        if (token != null) {
            intent.setData(Uri.fromParts("orryn", token, null)).putExtra(EXTRA_TOKEN, token);
        }
        return PendingIntent.getService(this, 1, intent,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    private Notification.Builder plain(String channel, String title) {
        return new Notification.Builder(this, channel)
                .setSmallIcon(R.drawable.ic_stat_orryn)
                .setColor(AMBER)
                .setContentTitle(title)
                .setContentIntent(openApp());
    }

    private void show() {
        manager().notify(ID, notice());
        String token = view.optString("token");
        if (token.isEmpty() || OrrynActivity.visible) {
            if (!asked.isEmpty()) {
                manager().cancel(QUESTION_ID);
                asked = "";
            }
        } else if (!token.equals(asked)) {
            asked = token;
            manager().notify(QUESTION_ID, question(token));
        }
    }

    private Notification question(String token) {
        manager().createNotificationChannel(new NotificationChannel(QUESTIONS,
                "Steps that need your OK", NotificationManager.IMPORTANCE_HIGH));
        String text = view.optString("question");
        Notification.Builder builder = plain(QUESTIONS, view.optString("asks"))
                .setContentText(text)
                .setStyle(new Notification.BigTextStyle().bigText(text))
                .setCategory(Notification.CATEGORY_STATUS)
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setPublicVersion(plain(QUESTIONS, "Orryn needs your OK").build())
                .setAutoCancel(true);
        if (view.optBoolean("short")) {
            Notification.Action.Builder allow = new Notification.Action.Builder(
                    null, view.optString("accept"), act(ALLOW, token));
            builder.addAction(allow.setAuthenticationRequired(true).build())
                    .addAction(new Notification.Action.Builder(
                            null, "Skip", act(SKIP, token)).build());
        }
        return builder.build();
    }

    private Notification notice() {
        manager().createNotificationChannel(new NotificationChannel(CHANNEL,
                "Replies in progress", NotificationManager.IMPORTANCE_LOW));
        String title = view.optString("title", "Starting…");
        String text = view.optString("text");
        String steps = view.optString("steps");
        String whole = steps.isEmpty() ? text : text.isEmpty() ? steps : steps + "\n" + text;
        Notification.Builder builder = plain(CHANNEL, title)
                .setContentText(text)
                .setStyle(new Notification.BigTextStyle().bigText(whole))
                .setProgress(0, 0, view.optString("token").isEmpty())
                .setCategory(Notification.CATEGORY_PROGRESS)
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setPublicVersion(plain(CHANNEL, "Orryn is working").build())
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .addAction(new Notification.Action.Builder(
                        null, "Stop", act(STOP, null)).build());
        int done = view.optInt("done");
        if (done > 0) {
            builder.setSubText(done == 1 ? "1 step done" : done + " steps done");
        }
        long started = view.optLong("started");
        if (started > 0) {
            builder.setWhen(started).setShowWhen(true).setUsesChronometer(true);
        }
        if (Build.VERSION.SDK_INT >= 31) {
            builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        }
        if (Build.VERSION.SDK_INT >= 36) {
            Bundle live = new Bundle();
            live.putBoolean("android.requestPromotedOngoing", true);
            builder.addExtras(live).setShortCriticalText(view.optString("chip", "Orryn"));
        }
        return builder.build();
    }

    private void finish() {
        manager().cancel(QUESTION_ID);
        asked = "";
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
    }

    @Override
    public void onDestroy() {
        if (lock != null && lock.isHeld()) {
            lock.release();
        }
        if (running == this) {
            running = null;
        }
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
