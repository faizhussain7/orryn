package com.mfhapps.orryn;

import android.app.Application;

public final class OrrynApplication extends Application {
    @Override
    public void onCreate() {
        super.onCreate();
        if (android.os.Build.VERSION.SDK_INT >= 28 && (getProcessName().endsWith(":browser") || getProcessName().endsWith(":private"))) {
            return;
        }
        System.loadLibrary("orryn");
        OrrynBridge.attach(this);
    }
}
