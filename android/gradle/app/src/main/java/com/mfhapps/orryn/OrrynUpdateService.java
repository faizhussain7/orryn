package com.mfhapps.orryn;

import android.app.Notification;
import android.app.NotificationManager;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;

import org.json.JSONException;
import org.json.JSONObject;

public final class OrrynUpdateService extends Service {
    private static final int ID = 0x0514;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    private static boolean wanted;
    private static boolean refused;
    private static OrrynUpdateService running;
    private static Notification notice;

    static boolean show(Context context, JSONObject args) throws JSONException {
        Notification next = OrrynNotices.build(context, args);
        MAIN.post(() -> {
            notice = next;
            if (!wanted) {
                wanted = true;
                refused = false;
                try {
                    context.startForegroundService(new Intent(context, OrrynUpdateService.class));
                } catch (RuntimeException notNow) {
                    refused = true;
                }
            }
            if (running != null || refused) {
                manager(context).notify(ID, next);
            }
        });
        return true;
    }

    static boolean hide(Context context) {
        MAIN.post(() -> {
            wanted = false;
            if (running != null) {
                running.finish();
            }
            manager(context).cancel(ID);
        });
        return true;
    }

    private static NotificationManager manager(Context context) {
        return context.getSystemService(NotificationManager.class);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        startForeground(ID, notice, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
        running = this;
        if (!wanted) {
            finish();
        }
        return START_NOT_STICKY;
    }

    @Override
    public void onTimeout(int startId, int type) {
        finish();
    }

    private void finish() {
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
    }

    @Override
    public void onDestroy() {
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
