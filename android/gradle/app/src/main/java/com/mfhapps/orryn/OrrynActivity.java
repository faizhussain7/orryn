package com.mfhapps.orryn;

import android.content.Intent;
import android.os.Bundle;

import dev.rune.RuneActivity;

public final class OrrynActivity extends RuneActivity {
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        OrrynBridge.setActivity(this);
        super.onCreate(savedInstanceState);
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
    }

    @Override
    protected void onResume() {
        super.onResume();
        OrrynBridge.returned();
    }

    @Override
    protected void onStop() {
        visible = false;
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
