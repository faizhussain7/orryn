package com.mfhapps.orryn;

import android.app.ActivityManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.os.Process;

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
    private static final String OPEN = "open";
    private static final String UPDATED = "orryn-updated";
    private static final String UNVERIFIED = "INSTALL_FAILED_VERIFICATION";
    private static final String STOPPED = "Google Play Protect stopped the update";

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
    private static volatile boolean unwatched;

    static boolean offered(Context context) {
        try {
            return !STORE.equals(context.getPackageManager()
                    .getInstallSourceInfo(context.getPackageName()).getInstallingPackageName());
        } catch (PackageManager.NameNotFoundException unknown) {
            return true;
        }
    }

    static boolean used(Context context) {
        if (OrrynActivity.visible || OrrynAssist.visible() || OrrynReplyService.working()
                || OrrynNotesService.noting || OrrynDictation.hearing()) {
            return true;
        }
        for (ActivityManager.RunningAppProcessInfo process : context
                .getSystemService(ActivityManager.class).getRunningAppProcesses()) {
            if (process.pid != Process.myPid() && process.importance
                    <= ActivityManager.RunningAppProcessInfo.IMPORTANCE_VISIBLE) {
                return true;
            }
        }
        return false;
    }

    static void offer(Context context, String path) {
        PackageInfo fresh = context.getPackageManager().getPackageArchiveInfo(path, 0);
        if (fresh == null) {
            return;
        }
        try {
            OrrynNotices.post(context, new JSONObject()
                    .put("id", OrrynNotices.UPDATE)
                    .put("title", "Orryn " + fresh.versionName + " is ready")
                    .put("body", "Tap to install it.")
                    .put("update", true));
        } catch (JSONException impossible) {
            throw new IllegalStateException(impossible);
        }
    }

    static boolean install(Context context, String path, boolean alone)
            throws IOException, InterruptedException {
        File file = new File(path);
        PackageInstaller installer = context.getPackageManager().getPackageInstaller();
        for (PackageInstaller.SessionInfo old : installer.getMySessions()) {
            installer.abandonSession(old.getSessionId());
        }
        PackageInstaller.SessionParams params = new PackageInstaller.SessionParams(
                PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        params.setAppPackageName(context.getPackageName());
        params.setSize(file.length());
        params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        CountDownLatch latch = new CountDownLatch(1);
        pending = latch;
        problem = "The update was not installed";
        unwatched = alone;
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
            remember(context, true, !alone && OrrynActivity.visible);
            session.commit(PendingIntent.getBroadcast(context, id,
                    new Intent(context, OrrynUpdates.class),
                    PendingIntent.FLAG_MUTABLE | PendingIntent.FLAG_UPDATE_CURRENT)
                    .getIntentSender());
            sent = true;
        } finally {
            if (!sent) {
                installer.abandonSession(id);
                remember(context, false, false);
            }
        }
        latch.await(10, TimeUnit.MINUTES);
        pending = null;
        if (problem != null) {
            remember(context, false, false);
            throw new IllegalStateException(problem);
        }
        return true;
    }

    private static void remember(Context context, boolean updating, boolean open) {
        context.getSharedPreferences(UPDATING, Context.MODE_PRIVATE).edit()
                .putBoolean(UPDATING, updating).putBoolean(OPEN, open).commit();
    }

    static void seen(Context context) {
        OrrynNotices.cancel(context, UPDATED);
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
                    if (!unwatched) {
                        return;
                    }
                    problem = null;
                    break;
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
                problem = String.valueOf(intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE))
                        .startsWith(UNVERIFIED) ? STOPPED : "You cancelled the update";
                break;
            case PackageInstaller.STATUS_FAILURE_BLOCKED:
                problem = STOPPED;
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
        OrrynUpdateCheck.forget(context);
        remove(new File(context.getFilesDir(), "orryn/update"));
        SharedPreferences kept = context.getSharedPreferences(UPDATING, Context.MODE_PRIVATE);
        boolean open = kept.getBoolean(OPEN, false);
        if (!kept.getBoolean(UPDATING, false)) {
            return;
        }
        remember(context, false, false);
        try {
            String version = context.getPackageManager()
                    .getPackageInfo(context.getPackageName(), 0).versionName;
            OrrynNotices.post(context, new JSONObject()
                    .put("id", UPDATED)
                    .put("title", "Orryn is updated")
                    .put("body", "Version " + version + " is ready. Tap to open it.")
                    .put("silent", !open));
        } catch (PackageManager.NameNotFoundException | JSONException impossible) {
            throw new IllegalStateException(impossible);
        }
        if (open) {
            context.startActivity(new Intent(context, OrrynActivity.class)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        }
    }
}
