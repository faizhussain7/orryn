package com.mfhapps.orryn;

import android.app.Activity;
import android.app.AlertDialog;
import android.graphics.Color;
import android.graphics.Insets;
import android.os.Bundle;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.webkit.WebView;
import android.widget.LinearLayout;

public final class PageActivity extends Activity {
    private static final int NO = 0;
    private static final int ONCE = 1;
    private static final int ALWAYS = 2;

    private static volatile String title = "";
    private static volatile String html;
    private static volatile String policy = "";
    private static volatile boolean dark;
    private static volatile boolean online;
    private static volatile PageActivity current;

    private WebView web;
    private AlertDialog question;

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

    static boolean ask(long number, String asked, String text, String accept, boolean lasting) {
        PageActivity page = current;
        if (page == null) {
            return false;
        }
        page.runOnUiThread(() -> page.question(number, asked, text, accept, lasting));
        return true;
    }

    static boolean close() {
        PageActivity page = current;
        if (page == null) {
            return false;
        }
        page.runOnUiThread(page::finish);
        return true;
    }

    static void prepare(String name, String document, String rules, boolean reaches, boolean night) {
        title = name;
        html = document;
        policy = rules;
        online = reaches;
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

    private void question(long number, String asked, String text, String accept, boolean lasting) {
        if (isFinishing()) {
            OrrynBridge.nativePageAnswer(number, NO);
            return;
        }
        AlertDialog.Builder builder = new AlertDialog.Builder(this, dark
                ? android.R.style.Theme_DeviceDefault_Dialog_Alert
                : android.R.style.Theme_DeviceDefault_Light_Dialog_Alert)
                .setTitle(asked)
                .setMessage(text)
                .setPositiveButton(accept, (dialog, which) -> OrrynBridge.nativePageAnswer(number, ONCE))
                .setNegativeButton("Not now", (dialog, which) -> OrrynBridge.nativePageAnswer(number, NO))
                .setOnCancelListener(dialog -> OrrynBridge.nativePageAnswer(number, NO));
        if (lasting) {
            builder.setNeutralButton("Always", (dialog, which) -> OrrynBridge.nativePageAnswer(number, ALWAYS));
        }
        question = builder.show();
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
        return PageWeb.create(this, () -> html, policy, online, paper, new PageWeb.Listener() {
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
                        || kind.equals("improve") || kind.equals("undo") || kind.equals("app")) {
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
        if (question != null) {
            question.dismiss();
            question = null;
        }
        if (current == this) {
            current = null;
            OrrynBridge.nativePage("{\"t\":\"close\",\"v\":0}");
        }
        if (web != null) {
            web.destroy();
            web = null;
        }
        super.onDestroy();
    }
}
