package com.mfhapps.orryn;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;

import java.util.concurrent.TimeUnit;

public final class OrrynRoutines extends JobService {
    private static final int RUN = 0x051B;
    private static final int AGAIN = 0x051C;
    private static final long LATEST = TimeUnit.MINUTES.toMillis(5);

    private static volatile int running;

    private static native void nativeRun();

    private static native void nativePlan();

    private static native void nativeStop();

    static boolean wake(Context context, long at) {
        JobScheduler jobs = context.getSystemService(JobScheduler.class);
        int next = running == RUN ? AGAIN : RUN;
        for (int job : new int[] {RUN, AGAIN}) {
            if (job != running) {
                jobs.cancel(job);
            }
        }
        if (at == 0) {
            return true;
        }
        long wait = Math.max(0, at - System.currentTimeMillis());
        return jobs.schedule(new JobInfo.Builder(next, new ComponentName(context, OrrynRoutines.class))
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setMinimumLatency(wait)
                .setOverrideDeadline(wait + LATEST)
                .setPersisted(true)
                .build()) == JobScheduler.RESULT_SUCCESS;
    }

    @Override
    public boolean onStartJob(JobParameters job) {
        running = job.getJobId();
        new Thread(() -> {
            nativeRun();
            jobFinished(job, false);
            running = 0;
            nativePlan();
        }, "orryn-routines-job").start();
        return true;
    }

    @Override
    public boolean onStopJob(JobParameters job) {
        nativeStop();
        return true;
    }
}
