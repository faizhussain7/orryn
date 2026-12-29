package com.mfhapps.orryn;

import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.content.res.Resources;
import android.os.Bundle;

import dev.rune.RuneActivity;
import dev.rune.RuneView;

public final class OrrynActivity extends RuneActivity implements OrrynSize.Fitted {
    private Resources fitted;

    @Override
    protected void attachBaseContext(Context base) {
        super.attachBaseContext(base);
        fitted = OrrynSize.fitted(base);
    }

    @Override
    public Resources getResources() {
        return fitted == null ? super.getResources() : fitted;
    }

    @Override
    public void onConfigurationChanged(Configuration now) {
        super.onConfigurationChanged(now);
        fitText();
    }

    @Override
    public void fitText() {
        if (!OrrynSize.fit(getBaseContext(), fitted)) {
            return;
        }
        RuneView view = getRuneView();
        if (view.getWidth() > 0 && view.getHolder().getSurface().isValid()) {
            view.surfaceChanged(view.getHolder(), 0, view.getWidth(), view.getHeight());
        }
        view.requestApplyInsets();
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        OrrynBridge.setActivity(this);
        super.onCreate(savedInstanceState);
        fitText();
        OrrynUpdates.read(getIntent());
        OrrynAssist.read(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        OrrynUpdates.read(intent);
        OrrynAssist.read(intent);
    }

    static boolean visible;

    @Override
    protected void onStart() {
        super.onStart();
        visible = true;
        OrrynUpdates.seen(this);
        OrrynAssist.nativeSeen(true);
    }

    @Override
    protected void onResume() {
        super.onResume();
        OrrynBridge.returned();
    }

    @Override
    protected void onStop() {
        visible = false;
        OrrynAssist.nativeSeen(false);
        super.onStop();
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(requestCode, permissions, results);
        OrrynBridge.permissionAnswered(requestCode);
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            OrrynBars.apply(this);
        }
    }

    @Override
    protected void onDestroy() {
        OrrynWeb.gone(this);
        OrrynPreview.gone(this);
        OrrynBridge.clearActivity(this);
        super.onDestroy();
    }
}
