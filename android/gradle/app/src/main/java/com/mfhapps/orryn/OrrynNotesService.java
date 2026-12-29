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
import android.os.IBinder;

public final class OrrynNotesService extends Service {
    private static final String CHANNEL = "orryn.notes";
    private static final String STOP = "com.mfhapps.orryn.STOP_NOTES";
    private static final int AMBER = 0xFFE5A446;
    private static final int ID = 0x0516;

    static volatile boolean noting;

    private static native void nativeStop();

    static boolean keep(Context context, boolean on) {
        Intent intent = new Intent(context, OrrynNotesService.class);
        if (!on) {
            context.stopService(intent);
            return true;
        }
        try {
            context.startForegroundService(intent);
            return true;
        } catch (RuntimeException refused) {
            return false;
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        try {
            if (Build.VERSION.SDK_INT >= 30) {
                startForeground(ID, notice(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE);
            } else {
                startForeground(ID, notice());
            }
        } catch (RuntimeException refused) {
            nativeStop();
            stopSelf();
            return START_NOT_STICKY;
        }
        if (intent != null && STOP.equals(intent.getAction())) {
            nativeStop();
        }
        noting = true;
        return START_NOT_STICKY;
    }

    private Notification notice() {
        getSystemService(NotificationManager.class).createNotificationChannel(new NotificationChannel(
                CHANNEL, "Meeting notes", NotificationManager.IMPORTANCE_LOW));
        int kind = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
        PendingIntent stop = PendingIntent.getService(this, 5,
                new Intent(this, OrrynNotesService.class).setAction(STOP), kind);
        PendingIntent open = PendingIntent.getActivity(this, 6,
                new Intent(this, OrrynActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), kind);
        return new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.ic_stat_orryn)
                .setColor(AMBER)
                .setContentTitle("Taking notes")
                .setContentText("Orryn writes down what is said. The sound is not kept")
                .setContentIntent(open)
                .setOngoing(true)
                .setUsesChronometer(true)
                .setWhen(System.currentTimeMillis())
                .setShowWhen(true)
                .setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
                .addAction(new Notification.Action.Builder(null, "Stop and write the notes", stop).build())
                .build();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
