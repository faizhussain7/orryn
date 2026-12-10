package com.mfhapps.orryn;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;

public final class OrrynReplyService extends Service {
    private static final String CHANNEL = "orryn.replies";
    private static final String STOP = "com.mfhapps.orryn.STOP_REPLY";
    private static final int ID = 0x0512;
    private static final long LONGEST_REPLY_MS = 20 * 60 * 1000L;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    private static boolean wanted;
    private static OrrynReplyService running;

    private PowerManager.WakeLock lock;

    private static native void nativeStop();

    static void begin(Context context) {
        MAIN.post(() -> {
            wanted = true;
            try {
                context.startForegroundService(new Intent(context, OrrynReplyService.class));
            } catch (RuntimeException refused) {
                wanted = false;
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
        if (intent != null && STOP.equals(intent.getAction())) {
            wanted = false;
            nativeStop();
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

    private Notification notice() {
        getSystemService(NotificationManager.class).createNotificationChannel(
                new NotificationChannel(CHANNEL, "Replies in progress",
                        NotificationManager.IMPORTANCE_LOW));
        PendingIntent open = PendingIntent.getActivity(this, 0,
                new Intent(this, OrrynActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        PendingIntent stop = PendingIntent.getService(this, 1,
                new Intent(this, OrrynReplyService.class).setAction(STOP),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.ic_stat_orryn)
                .setColor(0xFFE5A446)
                .setContentTitle("Orryn is replying")
                .setContentText("Working on your device")
                .setProgress(0, 0, true)
                .setContentIntent(open)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .addAction(new Notification.Action.Builder(null, "Stop", stop).build())
                .build();
    }

    private void finish() {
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
