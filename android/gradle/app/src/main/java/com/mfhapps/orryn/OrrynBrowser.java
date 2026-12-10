package com.mfhapps.orryn;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.res.Configuration;
import android.net.Uri;

import androidx.browser.customtabs.CustomTabsIntent;

final class OrrynBrowser {
    private OrrynBrowser() {
    }

    static boolean open(Activity activity, Uri uri) {
        if (activity == null) {
            return false;
        }
        activity.runOnUiThread(() -> {
            int night = activity.getResources().getConfiguration().uiMode
                    & Configuration.UI_MODE_NIGHT_MASK;
            CustomTabsIntent tab = new CustomTabsIntent.Builder()
                    .setShowTitle(true)
                    .setShareState(CustomTabsIntent.SHARE_STATE_ON)
                    .setUrlBarHidingEnabled(true)
                    .setColorScheme(night == Configuration.UI_MODE_NIGHT_YES
                            ? CustomTabsIntent.COLOR_SCHEME_DARK
                            : CustomTabsIntent.COLOR_SCHEME_LIGHT)
                    .build();
            try {
                tab.launchUrl(activity, uri);
            } catch (ActivityNotFoundException ignored) {
                android.widget.Toast.makeText(activity, "No browser is installed",
                        android.widget.Toast.LENGTH_SHORT).show();
            }
        });
        return true;
    }
}
