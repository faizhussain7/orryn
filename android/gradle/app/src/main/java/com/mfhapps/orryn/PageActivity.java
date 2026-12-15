package com.mfhapps.orryn;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.graphics.Color;
import android.graphics.Insets;
import android.os.Bundle;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.webkit.JavascriptInterface;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayInputStream;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;

public final class PageActivity extends Activity {
    private static final String HOME = "https://page.orryn.invalid/";

    private static volatile String title = "";
    private static volatile String html;
    private static volatile String policy = "";
    private static volatile boolean dark;

    private WebView web;

    static void prepare(String name, String document, String rules, boolean night) {
        title = name;
        html = document;
        policy = rules;
        dark = night;
    }

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        if (html == null) {
            finish();
            return;
        }
        int paper = dark ? Color.rgb(22, 22, 23) : Color.WHITE;
        int ink = dark ? Color.rgb(242, 242, 240) : Color.rgb(20, 20, 21);

        LinearLayout bar = new LinearLayout(this);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(dp(20), 0, dp(8), 0);
        TextView name = text(title, ink, 17);
        name.setSingleLine(true);
        name.setEllipsize(TextUtils.TruncateAt.END);
        bar.addView(name, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1));
        TextView close = text("Done", dark ? Color.rgb(229, 164, 70) : Color.rgb(143, 90, 10), 15);
        close.setGravity(Gravity.CENTER);
        close.setPadding(dp(16), 0, dp(16), 0);
        close.setOnClickListener(view -> finish());
        bar.addView(close, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, dp(48)));

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(paper);
        root.setOnApplyWindowInsetsListener((target, insets) -> {
            Insets edges = insets.getInsets(WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            target.setPadding(edges.left, edges.top, edges.right, edges.bottom);
            return WindowInsets.CONSUMED;
        });
        root.addView(bar, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(52)));
        web = page(paper);
        root.addView(web, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1));
        setContentView(root);

        WindowInsetsController bars = getWindow().getInsetsController();
        if (bars != null) {
            int light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                    | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            bars.setSystemBarsAppearance(dark ? 0 : light, light);
        }
        web.loadUrl(HOME);
    }

    @SuppressLint("SetJavaScriptEnabled")
    private WebView page(int paper) {
        WebView view = new WebView(this);
        view.setBackgroundColor(paper);
        view.setOverScrollMode(View.OVER_SCROLL_NEVER);
        WebSettings settings = view.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setGeolocationEnabled(false);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);
        view.addJavascriptInterface(new Host(), "OrrynHost");
        view.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView from, WebResourceRequest request) {
                return true;
            }

            @Override
            public WebResourceResponse shouldInterceptRequest(WebView from, WebResourceRequest request) {
                String url = request.getUrl().toString();
                if (url.startsWith("data:") || url.startsWith("blob:")) {
                    return null;
                }
                boolean ours = url.equals(HOME);
                Map<String, String> headers = new HashMap<>();
                headers.put("Content-Security-Policy", policy);
                headers.put("Cache-Control", "no-store");
                byte[] body = ours ? html.getBytes(StandardCharsets.UTF_8) : new byte[0];
                return new WebResourceResponse("text/html", "utf-8", ours ? 200 : 403,
                        ours ? "OK" : "Blocked", headers, new ByteArrayInputStream(body));
            }

            @Override
            public boolean onRenderProcessGone(WebView from, RenderProcessGoneDetail detail) {
                finish();
                return true;
            }
        });
        return view;
    }

    private TextView text(String value, int color, int size) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextColor(color);
        view.setTextSize(TypedValue.COMPLEX_UNIT_SP, size);
        return view;
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    @Override
    protected void onDestroy() {
        if (web != null) {
            web.destroy();
            web = null;
        }
        super.onDestroy();
    }

    private final class Host {
        @JavascriptInterface
        public void post(String message) {
            String kind;
            try {
                kind = new JSONObject(message).optString("t");
            } catch (JSONException e) {
                return;
            }
            if (kind.equals("send") || kind.equals("error")) {
                OrrynBridge.nativePage(message);
            }
            if (kind.equals("send")) {
                runOnUiThread(PageActivity.this::finish);
            }
        }
    }
}
