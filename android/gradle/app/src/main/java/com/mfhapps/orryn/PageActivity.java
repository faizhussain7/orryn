package com.mfhapps.orryn;

import android.app.Activity;
import android.graphics.Color;
import android.graphics.Insets;
import android.os.Bundle;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.webkit.WebView;
import android.widget.LinearLayout;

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

    static boolean swap(String name, String document) {
        PageActivity page = current;
        if (page == null) {
            return false;
        }
        title = name;
        html = document;
        page.runOnUiThread(() -> {
            if (page.web != null) {
                page.web.loadUrl(PageWeb.HOME);
            }
        });
        return true;
    }

    private void insetsToPage() {
        if (web == null) {
            return;
        }
        float scale = getResources().getDisplayMetrics().density;
        web.evaluateJavascript("window.__orrynMode && window.__orrynMode(true, ["
                + (edges[0] / scale) + "," + (edges[1] / scale) + ","
                + (edges[2] / scale) + "," + (edges[3] / scale) + "])", null);
    }

    private int[] edges = new int[4];

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        if (html == null) {
            finish();
            return;
        }
        getWindow().setDecorFitsSystemWindows(false);
        getWindow().setStatusBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarContrastEnforced(false);
        int paper = dark ? Color.rgb(22, 22, 23) : Color.WHITE;

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(paper);
        root.setOnApplyWindowInsetsListener((target, insets) -> {
            Insets bars = insets.getInsets(WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout());
            Insets keys = insets.getInsets(WindowInsets.Type.ime());
            edges = new int[] {bars.top, bars.right, Math.max(bars.bottom, keys.bottom), bars.left};
            insetsToPage();
            return WindowInsets.CONSUMED;
        });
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
        return PageWeb.create(this, () -> html, policy, paper, new PageWeb.Listener() {
            @Override
            public void said(String kind, String message) {
                if (kind.equals("ready")) {
                    runOnUiThread(PageActivity.this::insetsToPage);
                }
                if (kind.equals("close")) {
                    runOnUiThread(PageActivity.this::finish);
                    return;
                }
                if (kind.equals("send") || kind.equals("error") || kind.equals("save") || kind.equals("tool")
                        || kind.equals("improve") || kind.equals("undo")) {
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
