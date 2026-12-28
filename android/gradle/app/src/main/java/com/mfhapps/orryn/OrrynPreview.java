package com.mfhapps.orryn;

import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.os.Handler;
import android.os.Looper;
import android.view.View;
import android.view.ViewGroup;
import android.webkit.WebView;
import android.widget.FrameLayout;

import java.io.ByteArrayOutputStream;

final class OrrynPreview {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final int WIDEST = 640;
    private static final int TALLEST = 720;
    private static final int SHORTEST = 80;
    private static final long LONGEST = 7000;
    private static final long SETTLE = 450;

    private static OrrynPreview current;

    private final Activity activity;
    private final String key;
    private final float density;
    private WebView web;
    private boolean taking;

    private OrrynPreview(Activity activity, String key) {
        this.activity = activity;
        this.key = key;
        density = activity.getResources().getDisplayMetrics().density;
    }

    static boolean show(Activity activity, String key, String html, String policy, boolean dark) {
        if (activity == null || activity.isFinishing() || !OrrynActivity.visible) {
            return false;
        }
        MAIN.post(() -> {
            if (current != null) {
                current.end(new byte[0]);
            }
            current = new OrrynPreview(activity, key);
            try {
                current.start(html, policy, dark);
            } catch (RuntimeException e) {
                current.end(new byte[0]);
            }
        });
        return true;
    }

    static void gone(Activity activity) {
        if (current != null && current.activity == activity) {
            current.end(new byte[0]);
        }
    }

    private void start(String html, String policy, boolean dark) {
        int paper = dark ? Color.rgb(22, 22, 23) : Color.WHITE;
        web = PageWeb.create(activity, () -> html, policy, false, paper, new PageWeb.Listener() {
            @Override
            public void said(String kind, String message) {
                if (kind.equals("ready") || kind.equals("error")) {
                    OrrynBridge.nativePreviewSaid(key, message);
                    MAIN.post(OrrynPreview.this::measure);
                }
            }

            @Override
            public void gone() {
                end(new byte[0]);
            }
        });
        web.setFocusable(false);
        web.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        int width = Math.min(activity.getResources().getDisplayMetrics().widthPixels, px(WIDEST));
        ViewGroup root = activity.findViewById(android.R.id.content);
        root.addView(web, 0, new FrameLayout.LayoutParams(width, px(TALLEST)));
        web.loadUrl(PageWeb.HOME);
        MAIN.postDelayed(this::measure, LONGEST);
    }

    private void measure() {
        if (web == null || taking) {
            return;
        }
        taking = true;
        web.evaluateJavascript(
                "document.body?Math.ceil(document.documentElement.getBoundingClientRect().height):0",
                value -> {
                    if (web == null) {
                        return;
                    }
                    int height = TALLEST;
                    try {
                        height = (int) Double.parseDouble(value);
                    } catch (NumberFormatException ignored) {
                        height = TALLEST;
                    }
                    ViewGroup.LayoutParams size = web.getLayoutParams();
                    size.height = px(Math.max(SHORTEST, Math.min(TALLEST, height)));
                    web.setLayoutParams(size);
                    MAIN.postDelayed(this::take, SETTLE);
                });
    }

    private void take() {
        if (web == null) {
            return;
        }
        Bitmap picture;
        try {
            picture = Bitmap.createBitmap(web.getWidth(), web.getHeight(), Bitmap.Config.ARGB_8888);
            Canvas canvas = new Canvas(picture);
            canvas.translate(-web.getScrollX(), -web.getScrollY());
            web.draw(canvas);
        } catch (IllegalArgumentException | OutOfMemoryError e) {
            end(new byte[0]);
            return;
        }
        close();
        new Thread(() -> {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            picture.compress(Bitmap.CompressFormat.JPEG, 92, out);
            picture.recycle();
            OrrynBridge.nativePreviewDone(key, out.toByteArray());
        }, "orryn-preview").start();
    }

    private void end(byte[] picture) {
        close();
        OrrynBridge.nativePreviewDone(key, picture);
    }

    private void close() {
        if (current == this) {
            current = null;
        }
        if (web == null) {
            return;
        }
        ViewGroup parent = (ViewGroup) web.getParent();
        if (parent != null) {
            parent.removeView(web);
        }
        web.destroy();
        web = null;
    }

    private int px(int value) {
        return Math.round(value * density);
    }
}
