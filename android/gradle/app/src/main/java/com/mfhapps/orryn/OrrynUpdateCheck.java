package com.mfhapps.orryn;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;

import java.util.concurrent.TimeUnit;

public final class OrrynUpdateCheck extends JobService {
    private static final int ID = 0x0515;

    private static native void nativeLook();

    static boolean watch(Context context, boolean on) {
        JobScheduler jobs = context.getSystemService(JobScheduler.class);
        if (!on) {
            jobs.cancel(ID);
            return true;
        }
        return jobs.getPendingJob(ID) != null || jobs.schedule(
                new JobInfo.Builder(ID, new ComponentName(context, OrrynUpdateCheck.class))
                        .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                        .setPeriodic(TimeUnit.HOURS.toMillis(12))
                        .setPersisted(true)
                        .build()) == JobScheduler.RESULT_SUCCESS;
    }

    @Override
    public boolean onStartJob(JobParameters job) {
        new Thread(() -> {
            nativeLook();
            jobFinished(job, false);
        }, "orryn-update-look").start();
        return true;
    }

    @Override
    public boolean onStopJob(JobParameters job) {
        return false;
    }
}
