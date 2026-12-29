package com.mfhapps.orryn;

import android.annotation.TargetApi;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;

import org.json.JSONArray;
import org.json.JSONObject;

public final class OrrynReplyService extends Service {
    private static final String CHANNEL = "orryn.replies";
    private static final String QUESTIONS = "orryn.approvals";
    private static final String STANDBY = "orryn.standby";
    private static final String PAUSE = "com.mfhapps.orryn.PAUSE_STANDBY";
    private static final String STOP = "com.mfhapps.orryn.STOP_REPLY";
    private static final String ALLOW = "com.mfhapps.orryn.ALLOW_STEP";
    private static final String SKIP = "com.mfhapps.orryn.SKIP_STEP";
    private static final String EXTRA_TOKEN = "token";
    private static final int AMBER = 0xFFE5A446;
    private static final int ID = 0x0512;
    private static final int QUESTION_ID = 0x0513;
    private static final int SEGMENT = 100;
    private static final int MOST_SEGMENTS = 7;
    private static final long LONGEST_REPLY_MS = 20 * 60 * 1000L;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    private static volatile boolean wanted;
    private static String standby = "";
    private static OrrynReplyService running;
    private static JSONObject view = new JSONObject();
    private static String asked = "";

    private PowerManager.WakeLock lock;
    private ConnectivityManager.NetworkCallback watching;

    static native void nativeStop();

    private static native void nativePause();

    private static native void nativeMoved();

    private static native void nativeAnswer(String token, boolean yes);

    static boolean working() {
        return wanted;
    }

    static void begin(Context context) {
        MAIN.post(() -> {
            wanted = true;
            view = new JSONObject();
            if (running != null) {
                running.settle();
            } else if (!start(context)) {
                wanted = false;
            }
        });
    }

    static void standBy(Context context, String words) {
        MAIN.post(() -> {
            standby = words;
            if (running != null) {
                running.settle();
            } else if (!words.isEmpty()) {
                start(context);
            }
        });
    }

    private static boolean start(Context context) {
        try {
            context.startForegroundService(new Intent(context, OrrynReplyService.class));
            return true;
        } catch (RuntimeException refused) {
            return false;
        }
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
                running.settle();
            }
        });
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? null : intent.getAction();
        if (STOP.equals(action)) {
            wanted = false;
            nativeStop();
        } else if (PAUSE.equals(action)) {
            standby = "";
            nativePause();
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
        settle();
        return START_NOT_STICKY;
    }

    private void settle() {
        if (wanted) {
            if (lock == null) {
                lock = getSystemService(PowerManager.class)
                        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "orryn:reply");
                lock.setReferenceCounted(false);
            }
            lock.acquire(LONGEST_REPLY_MS);
        } else {
            manager().cancel(QUESTION_ID);
            asked = "";
            if (lock != null && lock.isHeld()) {
                lock.release();
            }
        }
        watch(!standby.isEmpty());
        if (wanted || !standby.isEmpty()) {
            manager().notify(ID, notice());
        } else {
            running = null;
            stopForeground(STOP_FOREGROUND_REMOVE);
            stopSelf();
        }
    }

    private void watch(boolean on) {
        if (on == (watching != null)) {
            return;
        }
        ConnectivityManager networks = getSystemService(ConnectivityManager.class);
        if (!on) {
            networks.unregisterNetworkCallback(watching);
            watching = null;
            return;
        }
        watching = new ConnectivityManager.NetworkCallback() {
            private Network last;

            @Override
            public void onAvailable(Network network) {
                if (last != null && !network.equals(last)) {
                    nativeMoved();
                }
                last = network;
            }
        };
        networks.registerDefaultNetworkCallback(watching);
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
        if (token.isEmpty() || OrrynActivity.visible || OrrynAssist.visible()) {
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
                .setSubText(view.optString("title"))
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

    private Notification resting() {
        manager().createNotificationChannel(new NotificationChannel(STANDBY,
                "Ready for your computers", NotificationManager.IMPORTANCE_MIN));
        return plain(STANDBY, standby)
                .setContentText("Your computer can ask this phone while this is on")
                .setCategory(Notification.CATEGORY_SERVICE)
                .setVisibility(Notification.VISIBILITY_SECRET)
                .setOngoing(true)
                .setShowWhen(false)
                .addAction(new Notification.Action.Builder(
                        null, "Pause", act(PAUSE, null)).build())
                .build();
    }

    private Notification notice() {
        if (!wanted && !standby.isEmpty()) {
            return resting();
        }
        manager().createNotificationChannel(new NotificationChannel(CHANNEL,
                "Replies in progress", NotificationManager.IMPORTANCE_LOW));
        String title = view.optString("title", "Working on your reply");
        String status = view.optString("status", "Getting ready");
        boolean waiting = !view.optString("token").isEmpty();
        int done = view.optInt("done");
        Notification.Builder builder = plain(CHANNEL, title)
                .setContentText(status)
                .setCategory(Notification.CATEGORY_PROGRESS)
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setPublicVersion(plain(CHANNEL, "Orryn is working on a reply").build())
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
                .addAction(new Notification.Action.Builder(
                        null, "Stop", act(STOP, null)).build());
        long started = view.optLong("started");
        if (started > 0) {
            builder.setWhen(started).setShowWhen(true).setUsesChronometer(true);
        }
        if (Build.VERSION.SDK_INT >= 36) {
            if (done > 0) {
                builder.setSubText(done == 1 ? "1 step done" : done + " steps done");
            }
            OrrynNotices.promote(builder, view.optString("chip", "Orryn"));
            builder.setStyle(track(done, waiting));
        } else {
            StringBuilder whole = new StringBuilder();
            JSONArray steps = view.optJSONArray("steps");
            for (int at = 0; steps != null && at < steps.length(); at++) {
                whole.append("✓  ").append(steps.optString(at)).append('\n');
            }
            builder.setStyle(new Notification.BigTextStyle().bigText(whole.append(status)))
                    .setProgress(0, 0, !waiting);
        }
        return builder.build();
    }

    @TargetApi(36)
    private static Notification.ProgressStyle track(int done, boolean waiting) {
        Notification.ProgressStyle style = new Notification.ProgressStyle();
        if (done == 0) {
            return style.setProgressIndeterminate(!waiting);
        }
        int shown = Math.min(done, MOST_SEGMENTS);
        for (int at = 0; at <= shown; at++) {
            style.addProgressSegment(
                    new Notification.ProgressStyle.Segment(SEGMENT).setColor(AMBER));
        }
        return style.setStyledByProgress(true).setProgress(shown * SEGMENT + SEGMENT / 2);
    }

    @Override
    public void onDestroy() {
        watch(false);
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
