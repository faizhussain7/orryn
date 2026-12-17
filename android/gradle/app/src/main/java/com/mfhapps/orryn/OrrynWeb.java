package com.mfhapps.orryn;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.view.View;
import android.view.ViewGroup;
import android.webkit.CookieManager;
import android.webkit.GeolocationPermissions;
import android.webkit.JsPromptResult;
import android.webkit.JsResult;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;

import java.util.Locale;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

final class OrrynWeb {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static WebView web;
    private static String guard = "";
    private static boolean fresh = true;
    private static boolean shown;
    private static float[] frame = {0, 0, 0, 0};

    private OrrynWeb() {}

    private interface Work {
        String run() throws Exception;
    }

    private static String onMain(Work work) throws Exception {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            return work.run();
        }
        CountDownLatch done = new CountDownLatch(1);
        AtomicReference<String> reply = new AtomicReference<>("");
        AtomicReference<Exception> problem = new AtomicReference<>();
        MAIN.post(() -> {
            try {
                reply.set(work.run());
            } catch (Exception e) {
                problem.set(e);
            }
            done.countDown();
        });
        if (!done.await(10, TimeUnit.SECONDS)) {
            throw new IllegalStateException("The browser is busy");
        }
        if (problem.get() != null) {
            throw problem.get();
        }
        return reply.get();
    }

    static String go(Activity activity, String url, String rules) throws Exception {
        return onMain(() -> {
            guard = rules;
            if (web == null) {
                if (activity == null || activity.isFinishing()) {
                    throw new IllegalStateException("Open Orryn to use its browser");
                }
                start(activity);
            }
            web.loadUrl(url);
            return "";
        });
    }

    static String run(String script, long wait) throws Exception {
        CountDownLatch done = new CountDownLatch(1);
        AtomicReference<String> reply = new AtomicReference<>();
        MAIN.post(() -> {
            if (web == null) {
                done.countDown();
                return;
            }
            web.evaluateJavascript(script, value -> {
                reply.set(value);
                done.countDown();
            });
        });
        if (!done.await(wait, TimeUnit.MILLISECONDS) || reply.get() == null) {
            throw new IllegalStateException("The page did not answer");
        }
        return reply.get();
    }

    static String back() {
        MAIN.post(() -> {
            if (web != null && web.canGoBack()) {
                web.goBack();
            }
        });
        return "";
    }

    static String reload() {
        MAIN.post(() -> {
            if (web != null) {
                web.reload();
            }
        });
        return "";
    }

    static String close() {
        MAIN.post(OrrynWeb::stop);
        return "";
    }

    static void gone(Activity activity) {
        if (web != null && web.getContext() == activity) {
            stop();
        }
    }

    static String place(boolean visible, double x, double y, double width, double height) {
        MAIN.post(() -> {
            shown = visible;
            if (visible) {
                frame = new float[]{(float) x, (float) y, (float) width, (float) height};
            }
            arrange();
        });
        return "";
    }

    private static void arrange() {
        if (web == null) {
            return;
        }
        float density = web.getResources().getDisplayMetrics().density;
        int width = Math.round(frame[2] * density);
        int height = Math.round(frame[3] * density);
        FrameLayout.LayoutParams at = (FrameLayout.LayoutParams) web.getLayoutParams();
        if (width > 0 && height > 0 && (at.width != width || at.height != height)) {
            at.width = width;
            at.height = height;
            web.setLayoutParams(at);
        }
        boolean showing = shown && width > 0 && height > 0;
        web.setTranslationX(showing ? frame[0] * density : -20000);
        web.setTranslationY(frame[1] * density);
        web.setImportantForAccessibility(showing ? View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
                : View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        if (!showing && web.hasFocus()) {
            web.clearFocus();
        }
    }

    private static void stop() {
        if (web == null) {
            return;
        }
        ViewGroup parent = (ViewGroup) web.getParent();
        if (parent != null) {
            parent.removeView(web);
        }
        web.stopLoading();
        web.destroy();
        web = null;
    }

    private static boolean allowed(Uri url) {
        String scheme = url.getScheme();
        String host = url.getHost();
        if (scheme == null || host == null
                || !(scheme.equalsIgnoreCase("https") || scheme.equalsIgnoreCase("http"))) {
            return false;
        }
        host = host.toLowerCase(Locale.ROOT);
        if (!host.contains(".") || host.startsWith("[") || host.contains(":")) {
            return false;
        }
        for (String end : new String[]{".local", ".localhost", ".internal", ".lan"}) {
            if (host.endsWith(end)) {
                return false;
            }
        }
        if (host.matches("[0-9.]+")) {
            String[] parts = host.split("\\.");
            if (parts.length != 4) {
                return false;
            }
            int first = Integer.parseInt(parts[0]);
            int second = Integer.parseInt(parts[1]);
            return !(first == 0 || first == 10 || first == 127 || first >= 224
                    || first == 169 && second == 254 || first == 192 && second == 168
                    || first == 172 && second >= 16 && second < 32
                    || first == 100 && second >= 64 && second < 128);
        }
        return true;
    }

    @SuppressLint("SetJavaScriptEnabled")
    private static void start(Activity activity) {
        web = new WebView(activity);
        CookieManager cookies = CookieManager.getInstance();
        if (fresh) {
            fresh = false;
            cookies.removeAllCookies(null);
            WebStorage.getInstance().deleteAllData();
            web.clearCache(true);
        }
        cookies.setAcceptThirdPartyCookies(web, false);
        web.setBackgroundColor(Color.WHITE);
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setGeolocationEnabled(false);
        settings.setSaveFormData(false);
        settings.setSupportMultipleWindows(false);
        settings.setMediaPlaybackRequiresUserGesture(true);
        settings.setLoadWithOverviewMode(true);
        settings.setUseWideViewPort(true);
        settings.setBuiltInZoomControls(true);
        settings.setDisplayZoomControls(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setUserAgentString(WebSettings.getDefaultUserAgent(activity)
                .replace("; wv)", ")").replaceFirst("Version/\\S+ ", ""));
        web.setDownloadListener((url, agent, disposition, type, length) -> { });
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView from, WebResourceRequest request) {
                return request.isForMainFrame() && !allowed(request.getUrl());
            }

            @Override
            public void onPageStarted(WebView from, String url, Bitmap icon) {
                from.evaluateJavascript(guard, null);
            }

            @Override
            public boolean onRenderProcessGone(WebView from, RenderProcessGoneDetail detail) {
                stop();
                return true;
            }
        });
        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onJsAlert(WebView from, String url, String message, JsResult result) {
                result.cancel();
                return true;
            }

            @Override
            public boolean onJsConfirm(WebView from, String url, String message, JsResult result) {
                result.cancel();
                return true;
            }

            @Override
            public boolean onJsBeforeUnload(WebView from, String url, String message, JsResult result) {
                result.confirm();
                return true;
            }

            @Override
            public boolean onJsPrompt(WebView from, String url, String message, String initial,
                    JsPromptResult result) {
                result.cancel();
                return true;
            }

            @Override
            public void onPermissionRequest(PermissionRequest request) {
                request.deny();
            }

            @Override
            public void onGeolocationPermissionsShowPrompt(String origin,
                    GeolocationPermissions.Callback callback) {
                callback.invoke(origin, false, false);
            }
        });
        android.util.DisplayMetrics metrics = activity.getResources().getDisplayMetrics();
        activity.addContentView(web, new FrameLayout.LayoutParams(metrics.widthPixels,
                Math.max(1, metrics.heightPixels / 2)));
        arrange();
    }
}
