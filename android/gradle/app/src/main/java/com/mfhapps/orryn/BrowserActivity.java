package com.mfhapps.orryn;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Message;
import android.os.Process;
import android.util.Base64;
import android.view.ContextThemeWrapper;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.InputMethodManager;
import android.webkit.CookieManager;
import android.webkit.GeolocationPermissions;
import android.webkit.HttpAuthHandler;
import android.webkit.JavascriptInterface;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

public class BrowserActivity extends Activity {
    static final String EXTRA_URL = "url";
    private static final String BLANK = "about:blank";
    private static final int PICK_FILES = 1;
    private static final int COMPACT_BELOW = 700;
    private static final int ICONS_KEPT = 40;
    private static final int ICON_SIDE = 64;
    private static final String[] TRACKERS = {
        "adnxs.com", "adservice.google.com", "ads-twitter.com", "adsrvr.org",
        "amazon-adsystem.com", "analytics.tiktok.com", "clarity.ms", "connect.facebook.net",
        "criteo.com", "criteo.net", "doubleclick.net", "google-analytics.com",
        "googleadservices.com", "googlesyndication.com", "googletagmanager.com",
        "googletagservices.com", "hotjar.com", "mixpanel.com", "moatads.com", "outbrain.com",
        "pubmatic.com", "quantserve.com", "rubiconproject.com", "scorecardresearch.com",
        "segment.io", "taboola.com"
    };

    private static boolean prepared;

    private static final class Tab {
        WebView view;
        String url;
        String title = "";
        boolean loading;

        Tab(String url) {
            this.url = url;
        }

        boolean blank() {
            return url.equals(BLANK);
        }
    }

    private interface Reply {
        void answer(boolean ok, String value, String secret, int index);
    }

    private static final class Ask {
        final String kind;
        final String from;
        final String[] options;
        final Reply reply;

        Ask(String kind, String from, String[] options, Reply reply) {
            this.kind = kind;
            this.from = from;
            this.options = options;
            this.reply = reply;
        }
    }

    private final Handler main = new Handler(Looper.getMainLooper());
    private final List<Tab> tabs = new ArrayList<>();
    private final Map<String, String> icons = new LinkedHashMap<>();
    private BrowserStore store;
    private FrameLayout root;
    private LinearLayout column;
    private FrameLayout pages;
    private WebView chrome;
    private int active;
    private String panel = "";
    private String needle = "";
    private Ask ask;
    private View custom;
    private WebChromeClient.CustomViewCallback customDone;
    private ValueCallback<Uri[]> files;
    private volatile boolean blocking;

    boolean secluded() {
        return false;
    }

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        String url = getIntent().getStringExtra(EXTRA_URL);
        if (secluded()) {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        }
        try {
            prepare();
            store = new BrowserStore(getDir("browser", Context.MODE_PRIVATE), secluded());
            chrome = createChrome();
        } catch (RuntimeException unavailable) {
            external(url);
            finish();
            return;
        }
        blocking = store.on("block_trackers");
        if (!secluded() && store.on("clear_on_exit") && saved == null) {
            store.history.clear();
            store.tabs.clear();
            store.save();
            clearSiteData();
            chrome.clearCache(true);
        }

        pages = new FrameLayout(this);
        column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        column.addView(pages);
        column.addView(chrome);
        root = new FrameLayout(this);
        root.addView(column);
        root.setOnApplyWindowInsetsListener((target, insets) -> {
            Insets edges = insets.getInsets(WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            target.setPadding(edges.left, edges.top, edges.right, edges.bottom);
            return WindowInsets.CONSUMED;
        });
        setContentView(root);
        appearance();

        if (store.on("restore_tabs")) {
            for (String address : store.tabs) {
                tabs.add(new Tab(address));
            }
        }
        if (saved == null && url != null && !url.isEmpty()) {
            newTab(store.address(url));
        } else if (tabs.isEmpty()) {
            newTab(BLANK);
        } else {
            select(tabs.size() - 1);
        }
    }

    private void prepare() {
        if (prepared) {
            return;
        }
        if (secluded()) {
            erase(new File(getDataDir(), "app_webview_private"));
            erase(new File(getCacheDir(), "WebView_private"));
        }
        WebView.setDataDirectorySuffix(secluded() ? "private" : "browser");
        prepared = true;
    }

    private static void erase(File file) {
        File[] inside = file.listFiles();
        if (inside != null) {
            for (File child : inside) {
                erase(child);
            }
        }
        file.delete();
    }

    private boolean dark() {
        String theme = store.text("theme");
        if (theme.equals("light") || theme.equals("dark")) {
            return theme.equals("dark");
        }
        return (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
    }

    private int background() {
        return dark() ? Color.rgb(11, 11, 12) : Color.rgb(246, 244, 240);
    }

    private void appearance() {
        root.setBackgroundColor(background());
        WindowInsetsController bars = getWindow().getInsetsController();
        if (bars != null) {
            int light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                    | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            bars.setSystemBarsAppearance(dark() ? 0 : light, light);
        }
    }

    private Context themed() {
        String theme = store.text("theme");
        boolean forced = theme.equals("light") || theme.equals("dark");
        int style = !forced ? android.R.style.Theme_DeviceDefault_DayNight
                : theme.equals("dark") ? android.R.style.Theme_DeviceDefault_NoActionBar
                        : android.R.style.Theme_DeviceDefault_Light_NoActionBar;
        ContextThemeWrapper context = new ContextThemeWrapper(this, style);
        if (forced) {
            Configuration override = new Configuration();
            override.uiMode = theme.equals("dark") ? Configuration.UI_MODE_NIGHT_YES
                    : Configuration.UI_MODE_NIGHT_NO;
            context.applyOverrideConfiguration(override);
        }
        return context;
    }

    @SuppressLint({"SetJavaScriptEnabled", "AddJavascriptInterface"})
    private WebView createChrome() {
        WebView view = new WebView(themed());
        view.setBackgroundColor(background());
        view.getSettings().setJavaScriptEnabled(true);
        view.getSettings().setTextZoom(100);
        view.addJavascriptInterface(new Bridge(), "orryn");
        view.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView ignored, WebResourceRequest request) {
                return true;
            }

            @Override
            public boolean onRenderProcessGone(WebView ignored, RenderProcessGoneDetail detail) {
                recreate();
                return true;
            }
        });
        view.loadUrl("file:///android_asset/ui.html");
        return view;
    }

    private final class Bridge {
        @JavascriptInterface
        public void postMessage(String message) {
            main.post(() -> command(message));
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private WebView createPage(Tab tab) {
        WebView view = new WebView(themed());
        WebSettings settings = view.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setBuiltInZoomControls(true);
        settings.setDisplayZoomControls(false);
        settings.setUseWideViewPort(true);
        settings.setLoadWithOverviewMode(true);
        settings.setSupportMultipleWindows(true);
        if (secluded()) {
            settings.setCacheMode(WebSettings.LOAD_NO_CACHE);
        }
        applySettings(view);
        view.setWebViewClient(new PageClient(tab));
        view.setWebChromeClient(new PageChrome(tab));
        view.setDownloadListener((url, agent, disposition, type, length) -> external(url));
        view.setOnLongClickListener(pressed -> longPress(view));
        view.setFindListener((ordinal, count, done) -> {
            if (done) {
                found((count == 0 ? 0 : ordinal + 1) + "/" + count);
            }
        });
        pages.addView(view);
        return view;
    }

    private void applySettings(WebView view) {
        WebSettings settings = view.getSettings();
        settings.setTextZoom(store.zoom());
        if (store.on("desktop_site")) {
            settings.setUserAgentString(WebSettings.getDefaultUserAgent(this)
                    .replaceFirst("\\([^)]*\\)", "(X11; Linux x86_64)")
                    .replaceFirst("Version/\\S+ ", "")
                    .replace(" Mobile", ""));
        } else {
            settings.setUserAgentString(null);
        }
    }

    private Tab tab() {
        return active < tabs.size() ? tabs.get(active) : null;
    }

    private WebView page() {
        Tab tab = tab();
        return tab == null ? null : tab.view;
    }

    private boolean covered() {
        Tab tab = tab();
        return !panel.isEmpty() || tab == null || tab.blank();
    }

    private void arrange() {
        boolean compact = getResources().getConfiguration().screenWidthDp < COMPACT_BELOW;
        boolean covered = covered();
        View first = compact ? pages : chrome;
        if (column.getChildAt(0) != first) {
            column.removeView(first);
            column.addView(first, 0);
        }
        int bar = Math.round((compact ? 64 : 92) * getResources().getDisplayMetrics().density);
        int full = ViewGroup.LayoutParams.MATCH_PARENT;
        pages.setLayoutParams(new LinearLayout.LayoutParams(full, 0, 1));
        pages.setVisibility(covered ? View.GONE : View.VISIBLE);
        chrome.setLayoutParams(covered ? new LinearLayout.LayoutParams(full, 0, 1)
                : new LinearLayout.LayoutParams(full, bar));
        for (int i = 0; i < tabs.size(); i++) {
            WebView view = tabs.get(i).view;
            if (view != null) {
                view.setVisibility(i == active ? View.VISIBLE : View.GONE);
            }
        }
    }

    private void focus() {
        WebView page = page();
        if (covered() || page == null) {
            chrome.requestFocus();
        } else {
            page.requestFocus();
        }
    }

    private void newTab(String url) {
        tabs.add(new Tab(url));
        select(tabs.size() - 1);
    }

    private void select(int index) {
        if (index < 0 || index >= tabs.size()) {
            return;
        }
        active = index;
        Tab tab = tabs.get(index);
        if (tab.view == null) {
            tab.view = createPage(tab);
            if (!tab.blank() && !tab.url.isEmpty()) {
                tab.loading = true;
                tab.view.loadUrl(tab.url);
            }
        }
        hideCustom();
        setPanel("");
    }

    private void close(int index) {
        if (index < 0 || index >= tabs.size()) {
            return;
        }
        destroy(tabs.remove(index));
        if (tabs.isEmpty()) {
            finish();
            return;
        }
        int next = index < active ? active - 1 : active;
        boolean listing = panel.equals("tabs");
        select(Math.min(next, tabs.size() - 1));
        if (listing) {
            setPanel("tabs");
        }
    }

    private void destroy(Tab tab) {
        if (tab.view != null) {
            pages.removeView(tab.view);
            tab.view.destroy();
            tab.view = null;
        }
    }

    private void setPanel(String name) {
        if (!name.equals("dialog")) {
            dismiss();
        }
        panel = name;
        arrange();
        focus();
        update();
    }

    private void load(String url) {
        Tab tab = tab();
        if (tab != null && tab.view != null) {
            tab.url = url;
            tab.title = "";
            tab.loading = !url.equals(BLANK);
            tab.view.loadUrl(url);
        }
        setPanel("");
    }

    private String home() {
        String home = store.text("home");
        return home.isEmpty() ? BLANK : store.address(home);
    }

    private String currentUrl() {
        Tab tab = tab();
        return tab == null || tab.blank() ? "" : tab.url;
    }

    private void rememberTabs() {
        List<String> urls = new ArrayList<>();
        for (Tab tab : tabs) {
            if (BrowserStore.web(tab.url)) {
                urls.add(tab.url);
            }
        }
        if (!urls.isEmpty() && !urls.equals(store.tabs)) {
            store.tabs.clear();
            store.tabs.addAll(urls);
            store.save();
        }
    }

    private void update() {
        if (chrome == null || column == null) {
            return;
        }
        rememberTabs();
        try {
            JSONArray open = new JSONArray();
            for (int i = 0; i < tabs.size(); i++) {
                Tab tab = tabs.get(i);
                open.put(new JSONObject()
                        .put("title", tab.title.isEmpty() ? "New tab" : tab.title)
                        .put("url", tab.url)
                        .put("active", i == active));
            }
            Tab tab = tab();
            WebView page = page();
            String url = currentUrl();
            boolean start = tab == null || tab.blank();
            boolean listing = start || panel.equals("suggest");
            JSONObject state = new JSONObject()
                    .put("tabs", open)
                    .put("icons", new JSONObject(icons))
                    .put("url", url)
                    .put("loading", tab != null && tab.loading)
                    .put("back", page != null && page.canGoBack())
                    .put("forward", page != null && page.canGoForward())
                    .put("bookmarked", store.bookmarked(url))
                    .put("panel", panel)
                    .put("start", start)
                    .put("mobile", true)
                    .put("private", secluded())
                    .put("bookmarks", listing || panel.equals("bookmarks")
                            ? new JSONArray(store.bookmarks) : new JSONArray())
                    .put("history", listing || panel.equals("history")
                            ? new JSONArray(store.history) : new JSONArray())
                    .put("settings", store.settings)
                    .put("dialog", ask == null ? JSONObject.NULL : new JSONObject()
                            .put("kind", ask.kind)
                            .put("from", ask.from)
                            .put("options", new JSONArray(ask.options)));
            chrome.evaluateJavascript("window.update && update(" + state + ")", null);
        } catch (JSONException impossible) {
            throw new IllegalStateException(impossible);
        }
    }

    private void found(String count) {
        chrome.evaluateJavascript("found(" + JSONObject.quote(count) + ")", null);
    }

    private void find(String value, int step) {
        WebView page = page();
        if (page == null) {
            return;
        }
        if (value.isEmpty()) {
            needle = "";
            page.clearMatches();
        } else if (step == 0 || !value.equals(needle)) {
            needle = value;
            page.findAllAsync(value);
        } else {
            page.findNext(step > 0);
        }
    }

    private void command(String message) {
        if (isFinishing() || isDestroyed()) {
            return;
        }
        JSONObject command;
        try {
            command = new JSONObject(message);
        } catch (JSONException bad) {
            return;
        }
        String value = command.optString("value");
        int index = command.optInt("index", -1);
        String url = currentUrl();
        WebView page = page();
        switch (command.optString("do")) {
            case "ready":
                arrange();
                update();
                break;
            case "go":
            case "open":
                if (!value.trim().isEmpty()) {
                    load(store.address(value));
                }
                break;
            case "back":
                if (page != null) {
                    page.goBack();
                }
                setPanel("");
                break;
            case "forward":
                if (page != null) {
                    page.goForward();
                }
                setPanel("");
                break;
            case "reload":
                if (page != null) {
                    page.reload();
                }
                setPanel("");
                break;
            case "home":
                load(home());
                break;
            case "unvisit":
                store.unvisit(value);
                update();
                break;
            case "copy":
                copy(url);
                setPanel("");
                break;
            case "share":
                share(url);
                setPanel("");
                break;
            case "findopen":
                needle = "";
                setPanel("");
                chrome.requestFocus();
                getSystemService(InputMethodManager.class).showSoftInput(chrome, 0);
                break;
            case "find":
                find(value, command.optInt("step"));
                break;
            case "newtab":
                newTab(home());
                break;
            case "tab":
                select(index);
                break;
            case "close":
                close(index);
                break;
            case "panel":
                setPanel(value);
                break;
            case "bookmark":
                if (!url.isEmpty()) {
                    String title = tab().title;
                    store.toggleBookmark(title.isEmpty() ? url : title, url);
                    update();
                }
                break;
            case "forget":
                store.toggleBookmark("", value);
                update();
                break;
            case "set":
                change(command.optString("key"), value);
                break;
            case "clear":
                clear(value);
                update();
                break;
            case "external":
                external(url);
                setPanel("");
                break;
            case "answer":
                answer(command.optBoolean("ok"), value, command.optString("secret"), index);
                break;
            case "private":
                startActivity(new Intent(this, PrivateBrowserActivity.class));
                setPanel("");
                break;
            case "quit":
                finish();
                break;
            default:
                break;
        }
    }

    private void change(String key, String value) {
        store.set(key, value);
        blocking = store.on("block_trackers");
        if (key.equals("theme")) {
            rebuild();
            return;
        }
        for (Tab tab : tabs) {
            if (tab.view != null) {
                applySettings(tab.view);
            }
        }
        if (key.equals("desktop_site") && page() != null) {
            page().reload();
        }
        update();
    }

    private void rebuild() {
        for (Tab tab : tabs) {
            if (tab.view != null) {
                Bundle state = new Bundle();
                tab.view.saveState(state);
                destroy(tab);
                tab.view = createPage(tab);
                tab.view.restoreState(state);
            }
        }
        WebView old = chrome;
        int at = column.indexOfChild(old);
        chrome = createChrome();
        column.removeView(old);
        column.addView(chrome, at);
        old.destroy();
        appearance();
        arrange();
    }

    private void clearSiteData() {
        CookieManager.getInstance().removeAllCookies(null);
        CookieManager.getInstance().flush();
        WebStorage.getInstance().deleteAllData();
    }

    private void clear(String what) {
        switch (what) {
            case "history":
                store.history.clear();
                store.save();
                break;
            case "cookies":
                clearSiteData();
                break;
            case "cache":
                chrome.clearCache(true);
                break;
            default:
                break;
        }
    }

    private void put(Ask next) {
        dismiss();
        ask = next;
        setPanel("dialog");
    }

    private void dismiss() {
        Ask old = ask;
        ask = null;
        if (old != null) {
            old.reply.answer(false, "", "", -1);
        }
    }

    private void answer(boolean ok, String value, String secret, int index) {
        Ask current = ask;
        ask = null;
        setPanel("");
        if (current != null) {
            current.reply.answer(ok, value, secret, index);
        }
    }

    private boolean longPress(WebView view) {
        WebView.HitTestResult hit = view.getHitTestResult();
        int type = hit.getType();
        String target = hit.getExtra();
        boolean link = type == WebView.HitTestResult.SRC_ANCHOR_TYPE
                || type == WebView.HitTestResult.IMAGE_TYPE
                || type == WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE;
        if (!link || target == null || !BrowserStore.web(target)) {
            return false;
        }
        String[] options = {"Open in new tab", "Copy link", "Share link", "Open outside"};
        put(new Ask("select", target, options, (ok, value, secret, index) -> {
            if (!ok) {
                return;
            }
            if (index == 0) {
                newTab(target);
            } else if (index == 1) {
                copy(target);
            } else if (index == 2) {
                share(target);
            } else if (index == 3) {
                external(target);
            }
        }));
        return true;
    }

    private static String host(String url) {
        String host = Uri.parse(url).getHost();
        if (host == null) {
            return "";
        }
        return host.startsWith("www.") ? host.substring(4) : host;
    }

    private static boolean tracker(String host) {
        if (host == null) {
            return false;
        }
        String lower = host.toLowerCase(Locale.ROOT);
        for (String domain : TRACKERS) {
            if (lower.equals(domain) || lower.endsWith("." + domain)) {
                return true;
            }
        }
        return false;
    }

    private final class PageClient extends WebViewClient {
        private final Tab tab;

        PageClient(Tab tab) {
            this.tab = tab;
        }

        private void moved(String url) {
            boolean uncovers = tab.blank();
            if (url != null) {
                tab.url = url;
            }
            if (tab == tab() && uncovers != tab.blank()) {
                arrange();
            }
            update();
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            String url = request.getUrl().toString();
            String scheme = String.valueOf(request.getUrl().getScheme()).toLowerCase(Locale.ROOT);
            switch (scheme) {
                case "http":
                case "https":
                case "about":
                case "data":
                case "blob":
                    return false;
                case "mailto":
                case "tel":
                case "sms":
                case "geo":
                    external(url);
                    return true;
                default:
                    return true;
            }
        }

        @Override
        public void onPageStarted(WebView view, String url, Bitmap icon) {
            tab.loading = true;
            moved(url);
        }

        @Override
        public void doUpdateVisitedHistory(WebView view, String url, boolean reload) {
            moved(url);
        }

        @Override
        public void onPageFinished(WebView view, String url) {
            tab.loading = false;
            String title = view.getTitle();
            if (url != null) {
                store.visit(title == null || title.isEmpty() ? url : title, url);
            }
            moved(url);
        }

        @Override
        public WebResourceResponse shouldInterceptRequest(WebView view,
                WebResourceRequest request) {
            if (blocking && !request.isForMainFrame() && tracker(request.getUrl().getHost())) {
                return new WebResourceResponse("text/plain", "utf-8", 403, "Blocked",
                        Collections.emptyMap(), new ByteArrayInputStream(new byte[0]));
            }
            return null;
        }

        @Override
        public void onReceivedHttpAuthRequest(WebView view, HttpAuthHandler handler,
                String host, String realm) {
            put(new Ask("login", "Sign in to " + host, new String[0],
                    (ok, user, secret, index) -> {
                        if (ok) {
                            handler.proceed(user, secret);
                        } else {
                            handler.cancel();
                        }
                    }));
        }

        @Override
        public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
            recreate();
            return true;
        }
    }

    private final class PageChrome extends WebChromeClient {
        private final Tab tab;

        PageChrome(Tab tab) {
            this.tab = tab;
        }

        @Override
        public void onReceivedTitle(WebView view, String title) {
            tab.title = title == null || title.equals(BLANK) ? "" : title;
            update();
        }

        @Override
        public void onReceivedIcon(WebView view, Bitmap icon) {
            String host = view.getUrl() == null ? "" : host(view.getUrl());
            if (host.isEmpty() || icon == null) {
                return;
            }
            Bitmap small = icon.getWidth() > ICON_SIDE
                    ? Bitmap.createScaledBitmap(icon, ICON_SIDE, ICON_SIDE, true) : icon;
            ByteArrayOutputStream bytes = new ByteArrayOutputStream();
            small.compress(Bitmap.CompressFormat.PNG, 100, bytes);
            if (icons.size() >= ICONS_KEPT && !icons.containsKey(host)) {
                icons.clear();
            }
            icons.put(host, "data:image/png;base64,"
                    + Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP));
            update();
        }

        @Override
        public boolean onCreateWindow(WebView view, boolean dialog, boolean gesture,
                Message result) {
            if (!gesture) {
                return false;
            }
            Tab popup = new Tab("");
            tabs.add(popup);
            select(tabs.size() - 1);
            ((WebView.WebViewTransport) result.obj).setWebView(popup.view);
            result.sendToTarget();
            return true;
        }

        @Override
        public void onCloseWindow(WebView window) {
            close(tabs.indexOf(tab));
        }

        @Override
        public void onGeolocationPermissionsShowPrompt(String origin,
                GeolocationPermissions.Callback callback) {
            callback.invoke(origin, false, false);
        }

        @Override
        public void onShowCustomView(View view, CustomViewCallback callback) {
            hideCustom();
            custom = view;
            customDone = callback;
            view.setBackgroundColor(Color.BLACK);
            root.addView(view);
            column.setVisibility(View.GONE);
            fullscreen(true);
        }

        @Override
        public void onHideCustomView() {
            hideCustom();
        }

        @Override
        public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> callback,
                FileChooserParams params) {
            if (files != null) {
                files.onReceiveValue(null);
            }
            files = callback;
            Intent pick = params.createIntent();
            if (params.getMode() == FileChooserParams.MODE_OPEN_MULTIPLE) {
                pick.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
            }
            try {
                startActivityForResult(pick, PICK_FILES);
            } catch (ActivityNotFoundException none) {
                files = null;
                return false;
            }
            return true;
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != PICK_FILES || files == null) {
            return;
        }
        Uri[] chosen = null;
        if (result == RESULT_OK && data != null) {
            ClipData many = data.getClipData();
            if (many != null) {
                chosen = new Uri[many.getItemCount()];
                for (int i = 0; i < chosen.length; i++) {
                    chosen[i] = many.getItemAt(i).getUri();
                }
            } else if (data.getData() != null) {
                chosen = new Uri[] {data.getData()};
            }
        }
        files.onReceiveValue(chosen);
        files = null;
    }

    private void hideCustom() {
        if (custom == null) {
            return;
        }
        root.removeView(custom);
        custom = null;
        column.setVisibility(View.VISIBLE);
        fullscreen(false);
        customDone.onCustomViewHidden();
        customDone = null;
    }

    private void fullscreen(boolean on) {
        WindowInsetsController bars = getWindow().getInsetsController();
        if (bars == null) {
            return;
        }
        if (on) {
            bars.setSystemBarsBehavior(
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            bars.hide(WindowInsets.Type.systemBars());
        } else {
            bars.show(WindowInsets.Type.systemBars());
        }
    }

    private void external(String url) {
        if (url == null || url.isEmpty()) {
            return;
        }
        Intent open = new Intent(Intent.ACTION_VIEW, Uri.parse(url));
        try {
            startActivity(Intent.createChooser(open, null));
        } catch (ActivityNotFoundException none) {
            Toast.makeText(this, "No app can open this link", Toast.LENGTH_SHORT).show();
        }
    }

    private void copy(String url) {
        if (!url.isEmpty()) {
            getSystemService(ClipboardManager.class)
                    .setPrimaryClip(ClipData.newPlainText("Link", url));
        }
    }

    private void share(String url) {
        if (!url.isEmpty()) {
            Intent send = new Intent(Intent.ACTION_SEND)
                    .setType("text/plain")
                    .putExtra(Intent.EXTRA_TEXT, url);
            startActivity(Intent.createChooser(send, null));
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        String url = intent.getStringExtra(EXTRA_URL);
        if (column != null && url != null && !url.isEmpty()) {
            newTab(store.address(url));
        }
    }

    @Override
    public void onConfigurationChanged(Configuration configuration) {
        super.onConfigurationChanged(configuration);
        if (column != null) {
            appearance();
            arrange();
            update();
        }
    }

    @Override
    protected void onPause() {
        super.onPause();
        if (column != null) {
            for (Tab tab : tabs) {
                if (tab.view != null) {
                    tab.view.onPause();
                }
            }
            CookieManager.getInstance().flush();
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        for (Tab tab : tabs) {
            if (tab.view != null) {
                tab.view.onResume();
            }
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        WebView page = page();
        if (custom != null) {
            hideCustom();
        } else if (!panel.isEmpty()) {
            setPanel("");
        } else if (page != null && page.canGoBack()) {
            page.goBack();
        } else if (tabs.size() > 1) {
            close(active);
        } else {
            finish();
        }
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        if (column == null) {
            return;
        }
        if (secluded()) {
            clearSiteData();
            chrome.clearCache(true);
        }
        for (Tab tab : tabs) {
            destroy(tab);
        }
        column.removeView(chrome);
        chrome.destroy();
        if (secluded() && isFinishing()) {
            Process.killProcess(Process.myPid());
        }
    }
}
