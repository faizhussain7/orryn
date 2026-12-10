package com.mfhapps.orryn;

import android.os.Bundle;

import dev.rune.RuneActivity;

public final class OrrynActivity extends RuneActivity {
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        OrrynBridge.setActivity(this);
        super.onCreate(savedInstanceState);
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
        OrrynBridge.clearActivity(this);
        super.onDestroy();
    }
}
