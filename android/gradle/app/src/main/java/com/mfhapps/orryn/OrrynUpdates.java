package com.mfhapps.orryn;

import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

public final class OrrynUpdates extends BroadcastReceiver {
    private static final String STORE = "com.android.vending";
    private static final String UPDATING = "updating";

    static final String WANTED = "update";

    private static native void nativeWanted();

    static void read(Intent intent) {
        if (intent == null || !intent.getBooleanExtra(WANTED, false)) {
            return;
        }
        intent.removeExtra(WANTED);
        if ((intent.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) == 0) {
            nativeWanted();
        }
    }

    private static volatile CountDownLatch pending;
    private static volatile String problem;

    static boolean offered(Context context) {
        try {
            return !STORE.equals(context.getPackageManager()
                    .getInstallSourceInfo(context.getPackageName()).getInstallingPackageName());
        } catch (PackageManager.NameNotFoundException unknown) {
            return true;
        }
    }

    static boolean install(Context context, String path) throws IOException, InterruptedException {
        File file = new File(path);
        PackageInstaller installer = context.getPackageManager().getPackageInstaller();
        for (PackageInstaller.SessionInfo old : installer.getMySessions()) {
            installer.abandonSession(old.getSessionId());
        }
        PackageInstaller.SessionParams params = new PackageInstaller.SessionParams(
                PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        params.setAppPackageName(context.getPackageName());
        params.setSize(file.length());
        CountDownLatch latch = new CountDownLatch(1);
        pending = latch;
        problem = "The update was not installed";
        int id = installer.createSession(params);
        boolean sent = false;
        try (PackageInstaller.Session session = installer.openSession(id)) {
            try (InputStream from = new FileInputStream(file);
                 OutputStream to = session.openWrite("orryn.apk", 0, file.length())) {
                byte[] part = new byte[1 << 16];
                for (int size = from.read(part); size > 0; size = from.read(part)) {
                    to.write(part, 0, size);
                }
                session.fsync(to);
            }
            remember(context, true);
            session.commit(PendingIntent.getBroadcast(context, id,
                    new Intent(context, OrrynUpdates.class),
                    PendingIntent.FLAG_MUTABLE | PendingIntent.FLAG_UPDATE_CURRENT)
                    .getIntentSender());
            sent = true;
        } finally {
            if (!sent) {
                installer.abandonSession(id);
                remember(context, false);
            }
        }
        latch.await(10, TimeUnit.MINUTES);
        pending = null;
        if (problem != null) {
            remember(context, false);
            throw new IllegalStateException(problem);
        }
        return true;
    }

    private static void remember(Context context, boolean updating) {
        context.getSharedPreferences(UPDATING, Context.MODE_PRIVATE).edit()
                .putBoolean(UPDATING, updating).commit();
    }

    @Override
    public void onReceive(Context context, Intent intent) {
        if (Intent.ACTION_MY_PACKAGE_REPLACED.equals(intent.getAction())) {
            updated(context);
            return;
        }
        int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS,
                PackageInstaller.STATUS_FAILURE);
        switch (status) {
            case PackageInstaller.STATUS_PENDING_USER_ACTION: {
                Intent confirm = intent.getParcelableExtra(Intent.EXTRA_INTENT);
                if (confirm != null && !OrrynActivity.visible) {
                    OrrynNotices.confirm(context, confirm);
                    return;
                }
                if (confirm != null && OrrynBridge.start(confirm)) {
                    return;
                }
                problem = "Android could not show the install screen";
                break;
            }
            case PackageInstaller.STATUS_SUCCESS:
                problem = null;
                break;
            case PackageInstaller.STATUS_FAILURE_ABORTED:
                problem = "You cancelled the update";
                break;
            case PackageInstaller.STATUS_FAILURE_STORAGE:
                problem = "Not enough space to install the update";
                break;
            case PackageInstaller.STATUS_FAILURE_CONFLICT:
            case PackageInstaller.STATUS_FAILURE_INCOMPATIBLE:
                problem = "This update does not match the installed app. Install it from GitHub";
                break;
            default:
                problem = "Android did not install the update";
        }
        CountDownLatch waiting = pending;
        if (waiting != null) {
            waiting.countDown();
        }
    }

    private static void remove(File file) {
        File[] inside = file.listFiles();
        if (inside != null) {
            for (File each : inside) {
                remove(each);
            }
        }
        file.delete();
    }

    private static void updated(Context context) {
        OrrynNotices.cancel(context, OrrynNotices.UPDATE);
        remove(new File(context.getFilesDir(), "orryn/update"));
        if (!context.getSharedPreferences(UPDATING, Context.MODE_PRIVATE)
                .getBoolean(UPDATING, false)) {
            return;
        }
        remember(context, false);
        try {
            String version = context.getPackageManager()
                    .getPackageInfo(context.getPackageName(), 0).versionName;
            OrrynNotices.post(context, new JSONObject()
                    .put("id", "orryn-updated")
                    .put("title", "Orryn is updated")
                    .put("body", "Version " + version + " is ready. Tap to open it."));
        } catch (PackageManager.NameNotFoundException | JSONException ignored) {
            remember(context, false);
        }
    }
}
