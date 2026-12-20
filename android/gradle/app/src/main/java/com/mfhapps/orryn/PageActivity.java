package com.mfhapps.orryn;

import android.app.Activity;
import android.graphics.Color;
import android.graphics.Insets;
import android.os.Bundle;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.webkit.WebView;
import android.widget.LinearLayout;
import android.widget.TextView;

public final class PageActivity extends Activity {
    private static volatile String title = "";
    private static volatile String html;
    private static volatile String policy = "";
    private static volatile boolean dark;
    private static volatile PageActivity current;

    private WebView web;

    static boolean reply(String script) {
        PageActivity page = current;
        if (page == null) {
            return false;
        }
        page.runOnUiThread(() -> {
            if (page.web != null) {
                page.web.evaluateJavascript(script, null);
            }
        });
        return true;
    }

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
        current = this;
        web.loadUrl(PageWeb.HOME);
    }

    private WebView page(int paper) {
        return PageWeb.create(this, html, policy, paper, new PageWeb.Listener() {
            @Override
            public void said(String kind, String message) {
                if (kind.equals("send") || kind.equals("error") || kind.equals("save") || kind.equals("tool")) {
                    OrrynBridge.nativePage(message);
                }
                if (kind.equals("send")) {
                    runOnUiThread(PageActivity.this::finish);
                }
            }

            @Override
            public void gone() {
                finish();
            }
        });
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
        if (current == this) {
            current = null;
        }
        if (web != null) {
            web.destroy();
            web = null;
        }
        super.onDestroy();
    }
}
