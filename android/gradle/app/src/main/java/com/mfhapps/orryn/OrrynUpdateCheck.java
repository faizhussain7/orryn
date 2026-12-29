package com.mfhapps.orryn;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import android.net.ConnectivityManager;
import android.os.PersistableBundle;

import java.io.File;
import java.util.concurrent.TimeUnit;

public final class OrrynUpdateCheck extends JobService {
    private static final int LOOK = 0x0515;
    private static final int INSTALL = 0x0518;
    private static final String ALONE = "alone";
    private static final String PATH = "path";
    private static final long REST = TimeUnit.MINUTES.toMillis(5);

    private static native void nativeLook(boolean alone);

    static boolean watch(Context context, boolean on, boolean alone) {
        JobScheduler jobs = context.getSystemService(JobScheduler.class);
        if (!alone) {
            jobs.cancel(INSTALL);
        }
        if (!on) {
            jobs.cancel(LOOK);
            return true;
        }
        JobInfo set = jobs.getPendingJob(LOOK);
        if (set != null && set.getExtras().getInt(ALONE, -1) == (alone ? 1 : 0)) {
            return true;
        }
        PersistableBundle extras = new PersistableBundle();
        extras.putInt(ALONE, alone ? 1 : 0);
        return jobs.schedule(new JobInfo.Builder(LOOK, new ComponentName(context, OrrynUpdateCheck.class))
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setPeriodic(TimeUnit.HOURS.toMillis(12))
                .setPersisted(true)
                .setExtras(extras)
                .build()) == JobScheduler.RESULT_SUCCESS;
    }

    static boolean later(Context context, String path) {
        PersistableBundle extras = new PersistableBundle();
        extras.putString(PATH, path);
        return context.getSystemService(JobScheduler.class).schedule(
                new JobInfo.Builder(INSTALL, new ComponentName(context, OrrynUpdateCheck.class))
                        .setMinimumLatency(REST)
                        .setBackoffCriteria(REST, JobInfo.BACKOFF_POLICY_LINEAR)
                        .setPersisted(true)
                        .setExtras(extras)
                        .build()) == JobScheduler.RESULT_SUCCESS;
    }

    static void forget(Context context) {
        context.getSystemService(JobScheduler.class).cancel(INSTALL);
    }

    static boolean free(Context context) {
        ConnectivityManager network = context.getSystemService(ConnectivityManager.class);
        return network.getActiveNetwork() != null && !network.isActiveNetworkMetered();
    }

    @Override
    public boolean onStartJob(JobParameters job) {
        boolean install = job.getJobId() == INSTALL;
        new Thread(() -> {
            if (install) {
                jobFinished(job, !install(job.getExtras().getString(PATH, "")));
            } else {
                nativeLook(job.getExtras().getInt(ALONE, 0) == 1);
                jobFinished(job, false);
            }
        }, "orryn-update-look").start();
        return true;
    }

    private boolean install(String path) {
        if (!new File(path).isFile()) {
            return true;
        }
        if (OrrynUpdates.used(this)) {
            return false;
        }
        try {
            OrrynUpdates.install(getApplicationContext(), path, true);
        } catch (Exception refused) {
            OrrynUpdates.offer(this, path);
        }
        return true;
    }

    @Override
    public boolean onStopJob(JobParameters job) {
        return job.getJobId() == INSTALL;
    }
}
