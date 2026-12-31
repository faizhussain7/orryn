package com.mfhapps.orryn;

import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.WindowInsets;
import android.view.inputmethod.InputMethodManager;
import android.webkit.WebView;

import org.json.JSONArray;
import org.json.JSONException;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

final class OrrynWebHand {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final int STEPS = 10;
    private static final int BEAT = 16;
    private static final int PRESS = 50;

    private OrrynWebHand() {}

    static String touch(WebView web, String kind, JSONArray points) throws Exception {
        if (web == null) {
            return "false";
        }
        CountDownLatch done = new CountDownLatch(1);
        float[] from = kind.equals("enter") ? null : spot(points, 0);
        float[] to = kind.equals("drag") ? spot(points, 1) : from;
        MAIN.post(() -> {
            switch (kind) {
                case "enter": enter(web, done); break;
                case "move": hover(web, from, done); break;
                default: press(web, from, to, done);
            }
        });
        return String.valueOf(done.await(2, TimeUnit.SECONDS));
    }

    private static float[] spot(JSONArray points, int at) throws JSONException {
        JSONArray point = points.getJSONArray(at);
        return new float[]{(float) point.getDouble(0), (float) point.getDouble(1)};
    }

    private static MotionEvent event(long down, int action, float x, float y, int source) {
        MotionEvent event = MotionEvent.obtain(down, SystemClock.uptimeMillis(), action, x, y, 0);
        event.setSource(source);
        return event;
    }

    private static void send(WebView web, long down, int action, float x, float y) {
        MotionEvent event = event(down, action, x, y, InputDevice.SOURCE_TOUCHSCREEN);
        web.dispatchTouchEvent(event);
        event.recycle();
    }

    private static void press(WebView web, float[] from, float[] to, CountDownLatch done) {
        long down = SystemClock.uptimeMillis();
        boolean typing = keyboard(web);
        int steps = from == to ? 0 : STEPS;
        send(web, down, MotionEvent.ACTION_DOWN, from[0], from[1]);
        for (int at = 1; at <= steps; at++) {
            float part = at / (float) steps;
            MAIN.postDelayed(() -> send(web, down, MotionEvent.ACTION_MOVE,
                    from[0] + (to[0] - from[0]) * part, from[1] + (to[1] - from[1]) * part), PRESS + (long) at * BEAT);
        }
        MAIN.postDelayed(() -> {
            send(web, down, MotionEvent.ACTION_UP, to[0], to[1]);
            done.countDown();
            if (!typing) {
                MAIN.postDelayed(() -> quiet(web), 6 * PRESS);
            }
        }, PRESS + (long) (steps + 1) * BEAT);
    }

    private static void hover(WebView web, float[] at, CountDownLatch done) {
        MotionEvent event = event(SystemClock.uptimeMillis(), MotionEvent.ACTION_HOVER_MOVE, at[0], at[1], InputDevice.SOURCE_MOUSE);
        web.dispatchGenericMotionEvent(event);
        event.recycle();
        done.countDown();
    }

    private static void enter(WebView web, CountDownLatch done) {
        boolean typing = keyboard(web);
        web.requestFocus();
        web.dispatchKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_ENTER));
        web.dispatchKeyEvent(new KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_ENTER));
        done.countDown();
        if (!typing) {
            MAIN.postDelayed(() -> quiet(web), PRESS);
        }
    }

    private static boolean keyboard(WebView web) {
        WindowInsets insets = web.getRootWindowInsets();
        return insets != null && insets.isVisible(WindowInsets.Type.ime());
    }

    private static void quiet(WebView web) {
        InputMethodManager keyboard = web.getContext().getSystemService(InputMethodManager.class);
        if (keyboard != null && web.getWindowToken() != null && web.hasFocus()) {
            keyboard.hideSoftInputFromWindow(web.getWindowToken(), 0);
            web.clearFocus();
        }
    }
}
