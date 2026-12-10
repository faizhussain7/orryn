package com.mfhapps.orryn;

import android.app.Application;

public final class OrrynApplication extends Application {
    @Override
    public void onCreate() {
        super.onCreate();
        System.loadLibrary("orryn");
        OrrynBridge.attach(this);
    }
}
