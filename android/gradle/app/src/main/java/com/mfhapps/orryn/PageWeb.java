package com.mfhapps.orryn;

import android.annotation.SuppressLint;
import android.content.Context;
import android.view.View;
import android.webkit.JavascriptInterface;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayInputStream;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;

final class PageWeb {
    static final String HOME = "https://page.orryn.invalid/";

    interface Listener {
        void said(String kind, String message);

        void gone();
    }

    private PageWeb() {}

    @SuppressLint("SetJavaScriptEnabled")
    static WebView create(Context context, java.util.function.Supplier<String> html, String policy,
            boolean online, int paper, Listener listener) {
        WebView view = new WebView(context);
        view.setBackgroundColor(paper);
        view.setOverScrollMode(View.OVER_SCROLL_NEVER);
        WebSettings settings = view.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setGeolocationEnabled(false);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);
        view.addJavascriptInterface(new Host(listener), "OrrynHost");
        view.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView from, WebResourceRequest request) {
                return !online || request.isForMainFrame() || !"https".equals(request.getUrl().getScheme());
            }

            @Override
            public WebResourceResponse shouldInterceptRequest(WebView from, WebResourceRequest request) {
                String url = request.getUrl().toString();
                if (url.startsWith("data:") || url.startsWith("blob:")) {
                    return null;
                }
                boolean ours = url.equals(HOME);
                if (!ours && online && !request.isForMainFrame() && "https".equals(request.getUrl().getScheme())) {
                    return null;
                }
                Map<String, String> headers = new HashMap<>();
                headers.put("Content-Security-Policy", policy);
                headers.put("Cache-Control", "no-store");
                byte[] body = ours ? html.get().getBytes(StandardCharsets.UTF_8) : new byte[0];
                return new WebResourceResponse("text/html", "utf-8", ours ? 200 : 403,
                        ours ? "OK" : "Blocked", headers, new ByteArrayInputStream(body));
            }

            @Override
            public boolean onRenderProcessGone(WebView from, RenderProcessGoneDetail detail) {
                listener.gone();
                return true;
            }
        });
        return view;
    }

    private static final class Host {
        private final Listener listener;

        Host(Listener listener) {
            this.listener = listener;
        }

        @JavascriptInterface
        public void post(String message) {
            try {
                listener.said(new JSONObject(message).optString("t"), message);
            } catch (JSONException ignored) {
                return;
            }
        }
    }
}
