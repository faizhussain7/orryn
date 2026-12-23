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

public final class OrrynListenService extends Service {
    private static final String CHANNEL = "orryn.listening";
    private static final String OFF = "com.mfhapps.orryn.STOP_LISTENING";
    private static final int AMBER = 0xFFE5A446;
    private static final int ID = 0x0514;

    static void set(Context context, boolean on) {
        Intent intent = new Intent(context, OrrynListenService.class);
        if (!on) {
            OrrynAssist.nativeListen(false);
            context.stopService(intent);
            return;
        }
        try {
            context.startForegroundService(intent);
        } catch (RuntimeException refused) {
            OrrynAssist.refused(context);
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
            OrrynAssist.refused(this);
            stopSelf();
            return START_NOT_STICKY;
        }
        if (intent != null && OFF.equals(intent.getAction())) {
            OrrynAssist.listen(this, false);
        } else {
            OrrynAssist.nativeListen(true);
        }
        return START_NOT_STICKY;
    }

    private Notification notice() {
        getSystemService(NotificationManager.class).createNotificationChannel(new NotificationChannel(
                CHANNEL, "Listening for “Hey Orryn”", NotificationManager.IMPORTANCE_LOW));
        int kind = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
        PendingIntent off = PendingIntent.getService(this, 3,
                new Intent(this, OrrynListenService.class).setAction(OFF), kind);
        PendingIntent open = PendingIntent.getActivity(this, 4,
                new Intent(this, OrrynActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), kind);
        return new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.ic_stat_orryn)
                .setColor(AMBER)
                .setContentTitle("Listening for “Hey Orryn”")
                .setContentText("What it hears stays on this phone")
                .setContentIntent(open)
                .setOngoing(true)
                .setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
                .addAction(new Notification.Action.Builder(null, "Turn off", off).build())
                .build();
    }

    @Override
    public void onDestroy() {
        OrrynAssist.nativeListen(false);
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
