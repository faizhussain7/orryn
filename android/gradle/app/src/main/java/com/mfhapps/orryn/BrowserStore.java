package com.mfhapps.orryn;

import android.net.Uri;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

final class BrowserStore {
    private static final int HISTORY_LIMIT = 500;
    private static final String[] SWITCHES = {
        "desktop_site", "save_history", "block_trackers", "restore_tabs", "clear_on_exit"
    };

    final List<JSONObject> bookmarks = new ArrayList<>();
    final List<JSONObject> history = new ArrayList<>();
    final List<String> tabs = new ArrayList<>();
    final JSONObject settings = new JSONObject();
    private final File file;
    private final boolean secluded;

    BrowserStore(File folder, boolean secluded) {
        this.file = new File(folder, "browser.json");
        this.secluded = secluded;
        try {
            settings.put("search", "duckduckgo");
            settings.put("home", "");
            settings.put("zoom", 100);
            settings.put("theme", "system");
            settings.put("desktop_site", false);
            settings.put("save_history", true);
            settings.put("block_trackers", true);
            settings.put("restore_tabs", true);
            settings.put("clear_on_exit", false);
            if (file.isFile()) {
                load(new JSONObject(new String(Files.readAllBytes(file.toPath()),
                        StandardCharsets.UTF_8)));
            }
        } catch (IOException | JSONException unreadable) {
            tabs.clear();
        }
        if (secluded) {
            history.clear();
            tabs.clear();
        }
    }

    private void load(JSONObject data) throws JSONException {
        JSONObject saved = data.optJSONObject("settings");
        if (saved != null) {
            for (java.util.Iterator<String> keys = saved.keys(); keys.hasNext();) {
                String key = keys.next();
                settings.put(key, saved.get(key));
            }
        }
        pages(data.optJSONArray("bookmarks"), bookmarks);
        pages(data.optJSONArray("history"), history);
        JSONArray urls = data.optJSONArray("tabs");
        for (int i = 0; urls != null && i < urls.length(); i++) {
            tabs.add(urls.getString(i));
        }
    }

    private static void pages(JSONArray from, List<JSONObject> into) {
        for (int i = 0; from != null && i < from.length(); i++) {
            JSONObject page = from.optJSONObject(i);
            if (page != null) {
                into.add(page);
            }
        }
    }

    void save() {
        if (secluded) {
            return;
        }
        try {
            JSONObject data = new JSONObject()
                    .put("settings", settings)
                    .put("bookmarks", new JSONArray(bookmarks))
                    .put("history", new JSONArray(history))
                    .put("tabs", new JSONArray(tabs));
            File draft = new File(file.getParentFile(), "browser.new");
            Files.write(draft.toPath(), data.toString().getBytes(StandardCharsets.UTF_8));
            if (!draft.renameTo(file)) {
                draft.delete();
            }
        } catch (IOException | JSONException failed) {
            android.util.Log.w("OrrynBrowser", "could not save browser data", failed);
        }
    }

    boolean on(String key) {
        return settings.optBoolean(key);
    }

    String text(String key) {
        return settings.optString(key);
    }

    int zoom() {
        return settings.optInt("zoom", 100);
    }

    private static JSONObject page(String title, String url) {
        try {
            return new JSONObject().put("title", title).put("url", url);
        } catch (JSONException impossible) {
            throw new IllegalStateException(impossible);
        }
    }

    private static boolean remove(List<JSONObject> list, String url) {
        return list.removeIf(page -> page.optString("url").equals(url));
    }

    void visit(String title, String url) {
        if (secluded || !on("save_history") || !web(url)) {
            return;
        }
        remove(history, url);
        history.add(0, page(title, url));
        while (history.size() > HISTORY_LIMIT) {
            history.remove(history.size() - 1);
        }
        save();
    }

    void unvisit(String url) {
        remove(history, url);
        save();
    }

    boolean bookmarked(String url) {
        return bookmarks.stream().anyMatch(page -> page.optString("url").equals(url));
    }

    void toggleBookmark(String title, String url) {
        if (!remove(bookmarks, url) && web(url)) {
            bookmarks.add(0, page(title, url));
        }
        save();
    }

    void set(String key, String value) {
        try {
            if (key.equals("search") || key.equals("theme")) {
                settings.put(key, value);
            } else if (key.equals("home")) {
                settings.put(key, value.trim());
            } else if (key.equals("zoom")) {
                int zoom;
                try {
                    zoom = Integer.parseInt(value);
                } catch (NumberFormatException bad) {
                    zoom = 100;
                }
                settings.put(key, Math.max(50, Math.min(250, zoom)));
            } else if (java.util.Arrays.asList(SWITCHES).contains(key)) {
                settings.put(key, value.equals("true"));
            } else {
                return;
            }
        } catch (JSONException impossible) {
            throw new IllegalStateException(impossible);
        }
        save();
    }

    String address(String typed) {
        String value = typed.trim();
        if (web(value) || value.startsWith("about:") || value.startsWith("data:")) {
            return value;
        }
        String host = value.split("/", 2)[0];
        if (!value.matches(".*\\s.*") && (host.contains(".") || host.startsWith("localhost"))) {
            return "https://" + value;
        }
        String engine;
        switch (text("search")) {
            case "google":
                engine = "https://www.google.com/search";
                break;
            case "bing":
                engine = "https://www.bing.com/search";
                break;
            case "brave":
                engine = "https://search.brave.com/search";
                break;
            default:
                engine = "https://duckduckgo.com/";
        }
        return engine + "?q=" + Uri.encode(value);
    }

    static boolean web(String url) {
        String lower = url.toLowerCase(Locale.ROOT);
        return lower.startsWith("https://") || lower.startsWith("http://");
    }
}
