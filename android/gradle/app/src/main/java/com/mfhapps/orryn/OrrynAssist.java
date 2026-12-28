package com.mfhapps.orryn;

import android.app.StatusBarManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.service.voice.VoiceInteractionService;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

final class OrrynAssist {
    static final String AGAIN = "again";
    private static final String CHAT = "chat";
    private static final String TALK = "talk";
    private static final String KEPT = "assistant";
    private static final String LISTENING = "listening";
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    static OrrynAssistSession session;
    static OrrynAssistService service;
    static volatile JSONObject look = new JSONObject();
    static volatile JSONArray seen;

    private OrrynAssist() {}

    static native void nativeOpen(boolean locked);

    static native void nativeDo(String what);

    static native void nativeType(String text);

    static native void nativeAnswer(long id, boolean yes);

    static native void nativeListen(boolean on);

    static native void nativeSeen(boolean on);

    static native void nativeLevels(float[] into);

    private static native void nativeWanted(String chat, boolean talk);

    static boolean chosen(Context context) {
        return VoiceInteractionService.isActiveService(context,
                new ComponentName(context, OrrynAssistService.class));
    }

    static boolean visible() {
        return session != null;
    }

    static boolean open(boolean again) {
        OrrynAssistService now = service;
        if (now == null) {
            return false;
        }
        Bundle args = new Bundle();
        args.putBoolean(AGAIN, again);
        now.showSession(args, OrrynAssistSession.WANTS);
        return true;
    }

    static boolean show(JSONObject now) {
        look = now;
        MAIN.post(() -> {
            if (session != null) {
                session.render(now);
            } else if (!open(true)) {
                nativeDo("leave");
                OrrynBridge.talk();
            }
        });
        return true;
    }

    static JSONArray read() throws InterruptedException {
        OrrynAssistSession now = session;
        if (now != null) {
            CountDownLatch done = new CountDownLatch(1);
            MAIN.post(() -> {
                if (!now.look(done)) {
                    done.countDown();
                }
            });
            done.await(3, TimeUnit.SECONDS);
        }
        return seen;
    }

    static void hidden(boolean on) {
        MAIN.post(() -> {
            if (session != null) {
                session.veil(on);
            }
        });
    }

    static boolean hide() {
        MAIN.post(() -> {
            if (session != null) {
                session.dismiss();
            }
        });
        return true;
    }

    static boolean app(Context context, JSONObject args) throws JSONException {
        Intent intent = new Intent(context, OrrynActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP)
                .putExtra(CHAT, args.getString("chat"))
                .putExtra(TALK, args.getBoolean("talk"));
        MAIN.post(() -> context.startActivity(intent));
        return true;
    }

    static void read(Intent intent) {
        if (intent == null || !intent.hasExtra(CHAT)
                || (intent.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) {
            return;
        }
        String chat = intent.getStringExtra(CHAT);
        nativeWanted(chat == null ? "" : chat, intent.getBooleanExtra(TALK, false));
        intent.removeExtra(CHAT);
    }

    static Intent talk(Context context) {
        return new Intent(context, OrrynActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP)
                .putExtra(CHAT, "")
                .putExtra(TALK, true);
    }

    private static SharedPreferences kept(Context context) {
        return context.getSharedPreferences(KEPT, Context.MODE_PRIVATE);
    }

    static boolean listening(Context context) {
        return chosen(context) && kept(context).getBoolean(LISTENING, false);
    }

    static boolean listen(Context context, boolean on) {
        if (on && !chosen(context)) {
            return false;
        }
        kept(context).edit().putBoolean(LISTENING, on).apply();
        MAIN.post(() -> OrrynListenService.set(context, on));
        return true;
    }

    static void refused(Context context) {
        kept(context).edit().putBoolean(LISTENING, false).apply();
        nativeListen(false);
    }

    static JSONObject standing(Context context) throws JSONException {
        return new JSONObject()
                .put("chosen", chosen(context))
                .put("listening", listening(context))
                .put("tile", Build.VERSION.SDK_INT >= 33);
    }

    static boolean choose() {
        return OrrynBridge.start(new Intent(Settings.ACTION_VOICE_INPUT_SETTINGS))
                || OrrynBridge.start(new Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS));
    }

    static boolean tile(Context context) {
        if (Build.VERSION.SDK_INT < 33) {
            return false;
        }
        MAIN.post(() -> context.getSystemService(StatusBarManager.class).requestAddTileService(
                new ComponentName(context, OrrynTile.class), "Talk with Orryn",
                Icon.createWithResource(context, R.drawable.ic_stat_orryn), Runnable::run, done -> {}));
        return true;
    }
}
