package com.mfhapps.orryn;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;

import java.util.concurrent.TimeUnit;

public final class OrrynDocumentCheck extends JobService {
    private static final int LOOK = 0x051A;

    private static native void nativeDates();

    static boolean watch(Context context, boolean on) {
        JobScheduler jobs = context.getSystemService(JobScheduler.class);
        if (!on) {
            jobs.cancel(LOOK);
            return true;
        }
        if (jobs.getPendingJob(LOOK) != null) {
            return true;
        }
        return jobs.schedule(new JobInfo.Builder(LOOK, new ComponentName(context, OrrynDocumentCheck.class))
                .setPeriodic(TimeUnit.HOURS.toMillis(6))
                .setPersisted(true)
                .build()) == JobScheduler.RESULT_SUCCESS;
    }

    @Override
    public boolean onStartJob(JobParameters job) {
        new Thread(() -> {
            nativeDates();
            jobFinished(job, false);
        }, "orryn-document-dates").start();
        return true;
    }

    @Override
    public boolean onStopJob(JobParameters job) {
        return false;
    }
}
