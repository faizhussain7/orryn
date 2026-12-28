package com.mfhapps.orryn;

import android.app.Activity;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.content.res.Resources;
import android.os.Handler;
import android.os.Looper;

final class OrrynSize {
    interface Fitted {
        void fitText();
    }

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final String KEPT = "text-size";
    private static final String SIZE = "size";
    private static final String NARROWEST = "narrowest";

    private OrrynSize() {}

    static boolean set(Context context, Activity activity, double size, double narrowest) {
        kept(context).edit()
                .putFloat(SIZE, (float) size)
                .putFloat(NARROWEST, (float) narrowest)
                .apply();
        if (activity instanceof Fitted) {
            MAIN.post(((Fitted) activity)::fitText);
        }
        return true;
    }

    static Resources fitted(Context base) {
        Configuration own = new Configuration();
        own.fontScale = 0;
        own.densityDpi = density(base);
        return base.createConfigurationContext(own).getResources();
    }

    @SuppressWarnings("deprecation")
    static boolean fit(Context base, Resources fitted) {
        int density = density(base);
        if (fitted.getConfiguration().densityDpi == density) {
            return false;
        }
        Configuration now = new Configuration(fitted.getConfiguration());
        now.densityDpi = density;
        fitted.updateConfiguration(now, null);
        return true;
    }

    private static int density(Context base) {
        Configuration screen = base.getResources().getConfiguration();
        SharedPreferences kept = kept(base);
        float narrowest = kept.getFloat(NARROWEST, 0);
        float room = narrowest > 0 ? Math.max(1, screen.screenWidthDp / narrowest) : 1;
        return Math.round(screen.densityDpi * Math.min(kept.getFloat(SIZE, 1), room));
    }

    private static SharedPreferences kept(Context context) {
        return context.getSharedPreferences(KEPT, Context.MODE_PRIVATE);
    }
}
