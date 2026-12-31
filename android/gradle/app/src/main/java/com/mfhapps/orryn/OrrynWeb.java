package com.mfhapps.orryn;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.DownloadManager;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.os.Environment;
import android.webkit.URLUtil;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.File;
import java.io.FileOutputStream;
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

import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

final class OrrynWeb {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final Map<Integer, WebView> TABS = new HashMap<>();
    private static int now;
    private static volatile WebView web;
    private static String guard = "";
    private static String part = "";
    private static volatile String paper = "";
    private static boolean fresh = true;
    private static boolean shown;
    private static float[] frame = {0, 0, 0, 0};
    private static boolean keep;
    private static volatile long armedUntil;
    private static volatile long downloadId = -1;
    private static volatile String downloadName = "";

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

    static String go(Activity activity, String url, String rules, String inside, boolean keepLogins) throws Exception {
        return onMain(() -> {
            guard = rules;
            part = inside;
            paper = "";
            keep = keepLogins;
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

    static String part(long part, String request, long wait) throws Exception {
        return OrrynWebParts.one(web, part, request, wait);
    }

    static String parts(String request, long wait) throws Exception {
        return OrrynWebParts.every(web, request, wait);
    }

    static String touch(String kind, JSONArray points) throws Exception {
        return OrrynWebHand.touch(web, kind, points);
    }

    static String tab(int id) throws Exception {
        return onMain(() -> {
            if (web != null && id != now) {
                web.setVisibility(View.INVISIBLE);
                web.onPause();
            }
            now = id;
            web = TABS.get(id);
            if (web != null) {
                web.setVisibility(View.VISIBLE);
                web.onResume();
                arrange();
            }
            return "";
        });
    }

    static String drop(int id) {
        MAIN.post(() -> stop(TABS.get(id)));
        return "";
    }

    static String paper() {
        String found = paper;
        paper = "";
        return found;
    }

    static String shot() throws Exception {
        return onMain(() -> {
            if (web == null || web.getWidth() <= 0 || web.getHeight() <= 0) {
                throw new IllegalStateException("The browser is closed");
            }
            int width = web.getWidth();
            int height = web.getHeight();
            Bitmap bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
            web.draw(new Canvas(bitmap));
            int most = 1080;
            if (width > most) {
                bitmap = Bitmap.createScaledBitmap(bitmap, most, Math.round(height * (most / (float) width)), true);
            }
            File file = new File(web.getContext().getCacheDir(), "orryn-shot.jpg");
            try (FileOutputStream out = new FileOutputStream(file)) {
                bitmap.compress(Bitmap.CompressFormat.JPEG, 82, out);
            }
            return file.getAbsolutePath();
        });
    }

    static String download(String op) throws Exception {
        if (op.equals("arm")) {
            armedUntil = System.currentTimeMillis() + 60000;
            downloadId = -1;
            downloadName = "";
            return "";
        }
        JSONObject state = new JSONObject();
        if (downloadId == -2) {
            return state.put("state", "failed").toString();
        }
        if (downloadId < 0) {
            return state.put("state", "none").toString();
        }
        DownloadManager manager = (DownloadManager) web.getContext().getSystemService(Activity.DOWNLOAD_SERVICE);
        try (android.database.Cursor cursor = manager.query(new DownloadManager.Query().setFilterById(downloadId))) {
            if (cursor == null || !cursor.moveToFirst()) {
                return state.put("state", "failed").toString();
            }
            int status = cursor.getInt(cursor.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS));
            if (status == DownloadManager.STATUS_SUCCESSFUL) {
                File path = new File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS),
                        "Orryn/" + downloadName);
                return state.put("state", "done").put("path", path.getAbsolutePath()).toString();
            }
            if (status == DownloadManager.STATUS_FAILED) {
                return state.put("state", "failed").toString();
            }
        }
        return state.put("state", "running").toString();
    }

    static String wipe() {
        MAIN.post(() -> {
            CookieManager.getInstance().removeAllCookies(null);
            WebStorage.getInstance().deleteAllData();
            if (web != null) {
                web.clearCache(true);
            }
        });
        return "";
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
        MAIN.post(OrrynWeb::stopAll);
        return "";
    }

    static void gone(Activity activity) {
        if (TABS.values().stream().anyMatch(tab -> tab.getContext() == activity)) {
            stopAll();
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

    private static void stopAll() {
        for (WebView tab : TABS.values().toArray(new WebView[0])) {
            stop(tab);
        }
        now = 0;
    }

    private static void stop(WebView tab) {
        if (tab == null) {
            return;
        }
        TABS.values().remove(tab);
        ViewGroup parent = (ViewGroup) tab.getParent();
        if (parent != null) {
            parent.removeView(tab);
        }
        tab.stopLoading();
        tab.destroy();
        if (tab == web) {
            web = null;
        }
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
        WebView web = new WebView(activity);
        OrrynWeb.web = web;
        TABS.put(now, web);
        boolean guarded = OrrynWebParts.watch(web, guard, part);
        CookieManager cookies = CookieManager.getInstance();
        if (fresh) {
            fresh = false;
            if (!keep) {
                cookies.removeAllCookies(null);
                WebStorage.getInstance().deleteAllData();
                web.clearCache(true);
            }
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
        web.setDownloadListener((url, agent, disposition, type, length) -> {
            if (!allowed(Uri.parse(url))) {
                return;
            }
            if (System.currentTimeMillis() > armedUntil) {
                paper = "application/pdf".equalsIgnoreCase(type) ? url : "";
                return;
            }
            armedUntil = 0;
            String name = URLUtil.guessFileName(url, disposition, type).replaceAll("[/\\\\:]", "_");
            try {
                DownloadManager.Request request = new DownloadManager.Request(Uri.parse(url));
                String cookie = CookieManager.getInstance().getCookie(url);
                if (cookie != null) {
                    request.addRequestHeader("Cookie", cookie);
                }
                request.addRequestHeader("User-Agent", agent);
                request.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, "Orryn/" + name);
                request.setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED);
                DownloadManager manager = (DownloadManager) activity.getSystemService(Activity.DOWNLOAD_SERVICE);
                downloadName = name;
                downloadId = manager.enqueue(request);
            } catch (Exception e) {
                downloadId = -2;
            }
        });
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView from, WebResourceRequest request) {
                return request.isForMainFrame() && !allowed(request.getUrl());
            }

            @Override
            public void onPageStarted(WebView from, String url, Bitmap icon) {
                OrrynWebParts.clear(from);
                if (!guarded) {
                    from.evaluateJavascript(guard, null);
                }
            }

            @Override
            public boolean onRenderProcessGone(WebView from, RenderProcessGoneDetail detail) {
                stop(from);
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
