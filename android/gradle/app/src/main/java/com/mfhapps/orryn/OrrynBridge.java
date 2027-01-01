package com.mfhapps.orryn;

import android.Manifest;
import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ComponentName;
import android.content.ContentResolver;
import android.content.ContentUris;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.ImageDecoder;
import android.location.Location;
import android.location.LocationManager;
import android.media.MediaScannerConnection;
import android.net.ConnectivityManager;
import android.net.NetworkCapabilities;
import android.net.Uri;
import android.os.BatteryManager;
import android.os.Build;
import android.os.CancellationSignal;
import android.os.Environment;
import android.os.Looper;
import android.os.PowerManager;
import android.provider.AlarmClock;
import android.provider.CalendarContract;
import android.provider.ContactsContract;
import android.provider.DocumentsContract;
import android.provider.Settings;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.lang.ref.WeakReference;
import java.util.TimeZone;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

public final class OrrynBridge {
    private static final int PERMISSION_REQUEST = 0x0511;
    private static final int LONGEST_PHOTO = 2560;

    private static Context app;
    private static WeakReference<Activity> activity = new WeakReference<>(null);
    private static volatile CountDownLatch pendingPermission;
    private static volatile CountDownLatch pendingReturn;

    private OrrynBridge() {}

    private static native void nativeAttach(Context context);

    static native void nativePage(String message);

    static native void nativePageAnswer(long number, int reply);

    static native void nativePreviewSaid(String key, String message);

    static native void nativePreviewDone(String key, byte[] picture);

    static void attach(Context context) {
        app = context.getApplicationContext();
        nativeAttach(app);
    }

    static void setActivity(Activity current) {
        activity = new WeakReference<>(current);
        nativeAttach(current);
    }

    static void clearActivity(Activity gone) {
        if (activity.get() == gone) {
            activity = new WeakReference<>(null);
        }
    }

    static void returned() {
        CountDownLatch waiting = pendingReturn;
        if (waiting != null) {
            waiting.countDown();
        }
    }

    static void permissionAnswered(int requestCode) {
        CountDownLatch waiting = pendingPermission;
        if (requestCode == PERMISSION_REQUEST && waiting != null) {
            waiting.countDown();
        }
    }

    public static String call(String method, String argsJson) {
        try {
            Object value = dispatch(method, new JSONObject(argsJson));
            return new JSONObject().put("ok", value == null ? JSONObject.NULL : value).toString();
        } catch (Exception e) {
            String message = e.getMessage();
            try {
                return new JSONObject()
                        .put("err", message == null ? e.getClass().getSimpleName() : message)
                        .toString();
            } catch (JSONException impossible) {
                return "{\"err\":\"unknown error\"}";
            }
        }
    }

    private static Object dispatch(String method, JSONObject args) throws Exception {
        switch (method) {
            case "checkPermission": return granted(args.getString("key"));
            case "requestPermission": return request(args.getString("key"));
            case "openAppSettings":
                return start(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                        Uri.fromParts("package", app.getPackageName(), null)));
            case "openUrl": return openUrl(args.getString("url"));
            case "openOutside": return openOutside(args.getString("url"));
            case "openPage":
                PageActivity.prepare(args.getString("title"), args.getString("html"),
                        args.getString("policy"), args.getBoolean("online"), args.getBoolean("dark"));
                return start(new Intent(app, PageActivity.class));
            case "askPage":
                return PageActivity.ask(args.getLong("number"), args.getString("title"), args.getString("text"),
                        args.getString("accept"), args.getBoolean("lasting"));
            case "closePage": return PageActivity.close();
            case "replyPage": return PageActivity.reply(args.getString("script"));
            case "swapPage": return PageActivity.swap(args.getString("title"), args.getString("html"));
            case "previewPage":
                return OrrynPreview.show(activity.get(), args.getString("key"), args.getString("html"),
                        args.getString("policy"), args.getBoolean("dark"));
            case "openSystem": return openSystem(args.getString("screen"));
            case "replyStart":
                OrrynReplyService.begin(app);
                return true;
            case "replyWait":
                OrrynReplyService.standBy(app, args.getString("words"));
                return true;
            case "replyUpdate":
                OrrynReplyService.update(args);
                return true;
            case "replyStop":
                OrrynReplyService.end();
                if (!args.getString("title").isEmpty() && !OrrynActivity.visible
                        && !OrrynAssist.visible()) {
                    OrrynNotices.post(app, args.put("id", "orryn-reply"));
                }
                return true;
            case "controlState": return OrrynControls.state(app, args.getString("name"));
            case "controlSet":
                return OrrynControls.set(app, args.getString("name"), args.getString("value"));
            case "controlPage": return OrrynControls.page(app, args.getString("name"));
            case "screenFind": return screenApp(args.getString("app"));
            case "screenOpen": return OrrynControlService.open(args.getString("id"), args.optString("link"));
            case "screenLook": return OrrynControlService.look();
            case "screenTap":
                return OrrynControlService.tap(args.getString("id"), args.getInt("item"),
                        args.getString("label"), args.getString("how"));
            case "screenType":
                return OrrynControlService.type(args.getString("id"), args.getInt("item"),
                        args.getString("text"));
            case "screenPress":
                return OrrynControlService.press(args.getString("id"), args.getString("key"));
            case "screenAct":
                return OrrynControlService.act(args.getString("id"), args.getJSONObject("act"));
            case "screenPicture":
                return OrrynControlService.picture(args.getString("id"), args.getString("path"));
            case "screenKeep":
                return OrrynControlService.keep(args.getString("from"), args.getString("name"));
            case "screenHand":
                return OrrynControlService.hand(args.getString("id"), args.getString("link"));
            case "screenAim": return OrrynControlService.aim(args.getJSONArray("place"));
            case "screenShow": return OrrynControlService.show();
            case "screenBusy": return OrrynControlService.busy();
            case "webGo":
                return OrrynWeb.go(activity.get(), args.getString("url"), args.getString("guard"),
                        args.getString("part"), args.optBoolean("keep"));
            case "webPart": return OrrynWeb.part(args.getLong("part"), args.getString("request"), args.getLong("wait"));
            case "webParts": return OrrynWeb.parts(args.getString("request"), args.getLong("wait"));
            case "webTouch": return OrrynWeb.touch(args.getString("kind"), args.getJSONArray("points"));
            case "webTab": return OrrynWeb.tab(args.getInt("id"));
            case "webDrop": return OrrynWeb.drop(args.getInt("id"));
            case "webPaper": return OrrynWeb.paper();
            case "webShot": return OrrynWeb.shot();
            case "webDownload": return OrrynWeb.download(args.getString("op"));
            case "webWipe": return OrrynWeb.wipe();
            case "webRun": return OrrynWeb.run(args.getString("script"), args.getLong("wait"));
            case "webBack": return OrrynWeb.back();
            case "webReload": return OrrynWeb.reload();
            case "webClose": return OrrynWeb.close();
            case "webPlace":
                return OrrynWeb.place(args.getBoolean("shown"), args.getDouble("x"),
                        args.getDouble("y"), args.getDouble("width"), args.getDouble("height"));
            case "updateOffered": return OrrynUpdates.offered(app);
            case "updateAllowed":
                return app.getPackageManager().canRequestPackageInstalls()
                        || !args.getBoolean("alone") && activity.get() != null
                        && visit(activity.get(), "installs",
                                new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                                        Uri.fromParts("package", app.getPackageName(), null)));
            case "updateInstall": return OrrynUpdates.install(app, args.getString("path"), false);
            case "updateLater": return OrrynUpdateCheck.later(app, args.getString("path"));
            case "updateFree": return OrrynUpdateCheck.free(app);
            case "updateWatch":
                return OrrynUpdateCheck.watch(app, args.getBoolean("on"), args.getBoolean("alone"));
            case "datesWatch": return OrrynDocumentCheck.watch(app, args.getBoolean("on"));
            case "routinesWake": return OrrynRoutines.wake(app, args.getLong("at"));
            case "scanPages":
                return OrrynScans.pages(args.getString("pdf"), args.getInt("most"), args.getInt("longest"));
            case "scanWords": return OrrynScans.words(args.getString("picture"));
            case "updateShow": return OrrynUpdateService.show(app, args);
            case "updateHide": return OrrynUpdateService.hide(app);
            case "textSize":
                return OrrynSize.set(app, activity.get(), args.getDouble("size"), args.getDouble("narrowest"));
            case "systemBars": return OrrynBars.set(activity.get(), args.getBoolean("dark"));
            case "openFile": return openFile(args.getString("path"));
            case "openFolder": return openFolder(args.getString("path"));
            case "shareFile": return shareFile(args.getString("path"));
            case "appNames": return OrrynVoice.appNames(app);
            case "languages": return OrrynVoice.languages();
            case "removeEcho": return OrrynVoice.removeEcho(args.getInt("session"));
            case "speakToFile":
                return OrrynVoice.speakToFile(app, args.getString("language"), args.getString("text"),
                        (float) args.optDouble("pace", 1), args.getString("path"));
            case "assistSeen": return OrrynAssist.read();
            case "assistShow": return OrrynAssist.show(args);
            case "assistHide": return OrrynAssist.hide();
            case "assistApp": return OrrynAssist.app(app, args);
            case "assistStanding": return OrrynAssist.standing(app);
            case "assistChoose": return OrrynAssist.choose();
            case "assistTile": return OrrynAssist.tile(app);
            case "assistListen": return OrrynAssist.listen(app, args.getBoolean("on"));
            case "notesKeep": return OrrynNotesService.keep(app, args.getBoolean("on"));
            case "dictated":
                return OrrynDictation.heard(args.getLong("id"), args.getString("kind"), args.getString("text"));
            case "insert": return OrrynControlService.insert(args.getString("text"));
            case "openApp": return openApp(args.getString("name"));
            case "media": return OrrynSound.media(app, args.getString("action"));
            case "volume": return OrrynSound.volume(app, args.getString("action"), args.optInt("level"));
            case "timer": return timer(args.getInt("seconds"), args.optString("name", ""));
            case "openMaps":
                return start(new Intent(Intent.ACTION_VIEW,
                        Uri.parse("geo:0,0?q=" + Uri.encode(args.getString("query")))));
            case "shareText": return share(args.getString("text"), args.optString("subject", ""));
            case "calendars": return calendars();
            case "events": return events(args.getLong("start_ms"), args.getLong("end_ms"));
            case "createEvent": return createEvent(args);
            case "contacts": return contacts(args.getString("query"));
            case "locationEnabled": return locationEnabled();
            case "location": return location();
            case "battery": return battery();
            case "heat": return heat();
            case "photoToJpeg": return photoToJpeg(args.getString("from"), args.getString("to"));
            case "connectivity": return connectivity();
            case "deviceInfo":
                return new JSONObject()
                        .put("manufacturer", Build.MANUFACTURER)
                        .put("model", Build.MODEL);
            case "filesDir": return app.getFilesDir().getAbsolutePath();
            case "clipboardText": return clipboardText();
            case "notify": return OrrynNotices.post(app, args);
            case "notifyDesign": return OrrynNotices.design(app, args);
            case "notifyCancel": return OrrynNotices.cancel(app, args.getString("id"));
            case "listPhotos": return OrrynReports.listPhotos(app, args.getInt("limit"));
            case "bluetoothInfo": return OrrynReports.bluetoothInfo(app);
            case "phoneInfo": return OrrynReports.phoneInfo(app);
            case "sensorsInfo": return OrrynReports.sensorsInfo(app);
            case "hardwareCaps": return OrrynReports.hardwareCaps(app);
            case "keystoreWrap": return keystore(OrrynKeystore.wrap(args.getString("value")));
            case "keystoreUnwrap": return keystore(OrrynKeystore.unwrap(args.getString("value")));
            default: throw new IllegalArgumentException("unknown method " + method);
        }
    }

    private static String keystore(String result) {
        if (result.startsWith("ERR:")) {
            throw new IllegalStateException("Android Keystore: " + result.substring(4));
        }
        return result;
    }

    private static String[] permissionsFor(String key) {
        switch (key) {
            case "notifications":
                return Build.VERSION.SDK_INT >= 33
                        ? new String[]{Manifest.permission.POST_NOTIFICATIONS} : new String[0];
            case "contacts": return new String[]{Manifest.permission.READ_CONTACTS};
            case "calendar":
                return new String[]{Manifest.permission.READ_CALENDAR, Manifest.permission.WRITE_CALENDAR};
            case "location":
                return new String[]{Manifest.permission.ACCESS_FINE_LOCATION,
                        Manifest.permission.ACCESS_COARSE_LOCATION};
            case "photos":
                return new String[]{Build.VERSION.SDK_INT >= 33
                        ? Manifest.permission.READ_MEDIA_IMAGES
                        : Manifest.permission.READ_EXTERNAL_STORAGE};
            case "bluetooth":
                return Build.VERSION.SDK_INT >= 31
                        ? new String[]{Manifest.permission.BLUETOOTH_CONNECT} : new String[0];
            case "microphone": return new String[]{Manifest.permission.RECORD_AUDIO};
            default: throw new IllegalArgumentException("unknown permission " + key);
        }
    }

    private static boolean has(String permission) {
        return app.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
    }

    private static boolean granted(String key) {
        if (key.equals("files")) {
            return Environment.isExternalStorageManager();
        }
        if (key.equals("control")) {
            return OrrynControlService.allowed(app);
        }
        if (key.equals("installs")) {
            return app.getPackageManager().canRequestPackageInstalls();
        }
        String[] wanted = permissionsFor(key);
        if (wanted.length == 0) {
            return true;
        }
        if (key.equals("location")) {
            return has(wanted[0]) || has(wanted[1]);
        }
        for (String permission : wanted) {
            if (!has(permission)) {
                return false;
            }
        }
        return true;
    }

    private static synchronized boolean request(String key) throws InterruptedException {
        Activity current = activity.get();
        if (granted(key) || current == null) {
            return granted(key);
        }
        if (key.equals("files")) {
            return visit(current, key,
                    new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                            Uri.fromParts("package", app.getPackageName(), null)),
                    new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION));
        }
        if (key.equals("control")) {
            return visit(current, key, new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS));
        }
        CountDownLatch latch = new CountDownLatch(1);
        pendingPermission = latch;
        current.runOnUiThread(() -> current.requestPermissions(permissionsFor(key), PERMISSION_REQUEST));
        if (Looper.myLooper() != Looper.getMainLooper()) {
            latch.await(90, TimeUnit.SECONDS);
        }
        pendingPermission = null;
        return granted(key);
    }

    private static boolean visit(Activity current, String key, Intent... screens)
            throws InterruptedException {
        CountDownLatch latch = new CountDownLatch(1);
        pendingReturn = latch;
        current.runOnUiThread(() -> {
            for (Intent screen : screens) {
                if (start(screen)) {
                    return;
                }
            }
            latch.countDown();
        });
        if (Looper.myLooper() != Looper.getMainLooper()) {
            latch.await(5, TimeUnit.MINUTES);
            for (int tries = 0; tries < 15 && !granted(key); tries++) {
                Thread.sleep(200);
            }
        }
        pendingReturn = null;
        return granted(key);
    }

    static void talk() {
        start(OrrynAssist.talk(app));
    }

    static boolean start(Intent intent) {
        Activity current = activity.get();
        Context from = current != null ? current : app;
        if (current == null) {
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        }
        try {
            from.startActivity(intent);
            return true;
        } catch (android.content.ActivityNotFoundException e) {
            return false;
        }
    }

    private static boolean openSystem(String screen) {
        switch (screen) {
            case "notifications":
                return start(new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                        .putExtra(Settings.EXTRA_APP_PACKAGE, app.getPackageName()));
            case "battery":
                return start(new Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS));
            case "internet":
                return start(new Intent(Build.VERSION.SDK_INT >= 29
                        ? Settings.Panel.ACTION_INTERNET_CONNECTIVITY
                        : Settings.ACTION_WIRELESS_SETTINGS));
            case "storage":
                return start(new Intent(Settings.ACTION_INTERNAL_STORAGE_SETTINGS));
            case "display":
                return start(new Intent(Settings.ACTION_DISPLAY_SETTINGS));
            default:
                return false;
        }
    }

    private static Uri scanned(String path) throws InterruptedException {
        CountDownLatch done = new CountDownLatch(1);
        AtomicReference<Uri> found = new AtomicReference<>();
        MediaScannerConnection.scanFile(app, new String[]{path}, null, (scanned, uri) -> {
            found.set(uri);
            done.countDown();
        });
        return done.await(8, TimeUnit.SECONDS) ? found.get() : null;
    }

    private static boolean handOver(Intent intent) {
        try {
            return start(intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
        } catch (SecurityException e) {
            return false;
        }
    }

    private static String typeOf(Uri uri) {
        String type = app.getContentResolver().getType(uri);
        return type == null ? "*/*" : type;
    }

    private static boolean openFile(String path) throws InterruptedException {
        Uri uri = scanned(path);
        return uri != null && handOver(new Intent(Intent.ACTION_VIEW).setDataAndType(uri, typeOf(uri)));
    }

    private static boolean shareFile(String path) throws InterruptedException {
        Uri uri = scanned(path);
        if (uri == null) {
            return false;
        }
        Intent send = new Intent(Intent.ACTION_SEND).setType(typeOf(uri)).putExtra(Intent.EXTRA_STREAM, uri);
        send.setClipData(ClipData.newRawUri(null, uri));
        return handOver(Intent.createChooser(send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), null));
    }

    private static boolean openFolder(String path) {
        String storage = Environment.getExternalStorageDirectory().getPath();
        if (!path.equals(storage) && !path.startsWith(storage + "/")) {
            return false;
        }
        String inner = path.substring(storage.length()).replaceFirst("^/", "");
        Uri uri = DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", "primary:" + inner);
        return handOver(new Intent(Intent.ACTION_VIEW)
                .setDataAndType(uri, DocumentsContract.Document.MIME_TYPE_DIR));
    }

    static String appLabel(String packageName) {
        PackageManager packages = app.getPackageManager();
        try {
            return packages.getApplicationLabel(
                    packages.getApplicationInfo(packageName, 0)).toString();
        } catch (PackageManager.NameNotFoundException hidden) {
            return packageName;
        }
    }

    private static JSONObject screenApp(String name) throws JSONException {
        ComponentName found = findApp(name);
        if (found == null && name.trim().equalsIgnoreCase("settings")) {
            found = new Intent(Settings.ACTION_SETTINGS).resolveActivity(app.getPackageManager());
        }
        if (found == null) {
            throw new IllegalArgumentException("No installed app is called " + name);
        }
        return new JSONObject()
                .put("id", found.getPackageName())
                .put("name", appLabel(found.getPackageName()));
    }

    private static ComponentName findApp(String name) {
        String wanted = name.trim().toLowerCase(java.util.Locale.ROOT);
        PackageManager packages = app.getPackageManager();
        Intent home = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER);
        ActivityInfo best = null;
        int bestRank = 3;
        for (ResolveInfo found : packages.queryIntentActivities(home, 0)) {
            String label = found.loadLabel(packages).toString().toLowerCase(java.util.Locale.ROOT);
            int rank = label.equals(wanted) ? 0 : label.startsWith(wanted) ? 1 : label.contains(wanted) ? 2 : 3;
            if (rank < bestRank) {
                best = found.activityInfo;
                bestRank = rank;
            }
        }
        return best == null ? null : new ComponentName(best.packageName, best.name);
    }

    private static boolean timer(int seconds, String name) {
        if (seconds == 0) {
            return start(new Intent(AlarmClock.ACTION_SHOW_TIMERS));
        }
        Intent intent = new Intent(AlarmClock.ACTION_SET_TIMER)
                .putExtra(AlarmClock.EXTRA_LENGTH, seconds)
                .putExtra(AlarmClock.EXTRA_SKIP_UI, true);
        if (!name.isEmpty()) {
            intent.putExtra(AlarmClock.EXTRA_MESSAGE, name);
        }
        return start(intent);
    }

    private static boolean openApp(String name) {
        ComponentName found = findApp(name);
        return found != null && start(new Intent(Intent.ACTION_MAIN)
                .addCategory(Intent.CATEGORY_LAUNCHER)
                .setComponent(found)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }

    private static boolean openUrl(String url) {
        Uri uri = Uri.parse(url);
        String scheme = uri.getScheme() == null ? "" : uri.getScheme().toLowerCase(java.util.Locale.ROOT);
        String action;
        switch (scheme) {
            case "tel": action = Intent.ACTION_DIAL; break;
            case "sms":
            case "smsto":
            case "mailto": action = Intent.ACTION_SENDTO; break;
            case "http":
            case "https":
                if (android.os.Build.VERSION.SDK_INT >= 31 && activity.get() != null) {
                    return start(new Intent(activity.get(), BrowserActivity.class)
                            .putExtra(BrowserActivity.EXTRA_URL, url));
                }
                action = Intent.ACTION_VIEW;
                break;
            default: action = Intent.ACTION_VIEW;
        }
        return start(new Intent(action, uri));
    }

    private static boolean openOutside(String url) {
        Uri uri = Uri.parse(url);
        boolean mail = "mailto".equals(uri.getScheme());
        return start(new Intent(mail ? Intent.ACTION_SENDTO : Intent.ACTION_VIEW, uri));
    }

    private static boolean share(String text, String subject) {
        Intent send = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text);
        if (!subject.isEmpty() && !subject.equals("null")) {
            send.putExtra(Intent.EXTRA_SUBJECT, subject);
        }
        return start(Intent.createChooser(send, null));
    }

    private static String text(Cursor cursor, int column) {
        String value = cursor.getString(column);
        return value == null ? "" : value;
    }

    private static JSONArray calendars() throws JSONException {
        JSONArray out = new JSONArray();
        String[] columns = {
                CalendarContract.Calendars._ID,
                CalendarContract.Calendars.CALENDAR_DISPLAY_NAME,
                CalendarContract.Calendars.CALENDAR_ACCESS_LEVEL,
        };
        try (Cursor cursor = app.getContentResolver().query(
                CalendarContract.Calendars.CONTENT_URI, columns, null, null,
                CalendarContract.Calendars.IS_PRIMARY + " DESC")) {
            while (cursor != null && cursor.moveToNext()) {
                out.put(new JSONObject()
                        .put("id", text(cursor, 0))
                        .put("name", text(cursor, 1))
                        .put("is_read_only",
                                cursor.getInt(2) < CalendarContract.Calendars.CAL_ACCESS_CONTRIBUTOR));
            }
        }
        return out;
    }

    private static JSONArray events(long startMs, long endMs) throws JSONException {
        JSONArray out = new JSONArray();
        Uri.Builder uri = CalendarContract.Instances.CONTENT_URI.buildUpon();
        ContentUris.appendId(uri, startMs);
        ContentUris.appendId(uri, endMs);
        String[] columns = {
                CalendarContract.Instances.TITLE,
                CalendarContract.Instances.DESCRIPTION,
                CalendarContract.Instances.EVENT_LOCATION,
                CalendarContract.Instances.BEGIN,
                CalendarContract.Instances.END,
                CalendarContract.Instances.ALL_DAY,
        };
        try (Cursor cursor = app.getContentResolver().query(
                uri.build(), columns, null, null, CalendarContract.Instances.BEGIN + " ASC")) {
            while (cursor != null && cursor.moveToNext() && out.length() < 100) {
                out.put(new JSONObject()
                        .put("title", text(cursor, 0))
                        .put("description", text(cursor, 1))
                        .put("location", text(cursor, 2))
                        .put("start_ms", cursor.getLong(3))
                        .put("end_ms", cursor.getLong(4))
                        .put("all_day", cursor.getInt(5) != 0));
            }
        }
        return out;
    }

    private static boolean createEvent(JSONObject args) throws JSONException {
        ContentValues values = new ContentValues();
        values.put(CalendarContract.Events.CALENDAR_ID, Long.parseLong(args.getString("calendar_id")));
        values.put(CalendarContract.Events.TITLE, args.getString("title"));
        values.put(CalendarContract.Events.DESCRIPTION, args.getString("description"));
        values.put(CalendarContract.Events.EVENT_LOCATION, args.getString("location"));
        values.put(CalendarContract.Events.DTSTART, args.getLong("start_ms"));
        values.put(CalendarContract.Events.DTEND, args.getLong("end_ms"));
        values.put(CalendarContract.Events.EVENT_TIMEZONE, TimeZone.getDefault().getID());
        if (app.getContentResolver().insert(CalendarContract.Events.CONTENT_URI, values) == null) {
            throw new IllegalStateException("The calendar rejected the event");
        }
        return true;
    }

    private static JSONArray contacts(String query) throws JSONException {
        JSONArray out = new JSONArray();
        ContentResolver resolver = app.getContentResolver();
        Uri uri = query.isEmpty()
                ? ContactsContract.Contacts.CONTENT_URI
                : Uri.withAppendedPath(ContactsContract.Contacts.CONTENT_FILTER_URI, Uri.encode(query));
        String[] columns = {ContactsContract.Contacts._ID, ContactsContract.Contacts.DISPLAY_NAME_PRIMARY};
        try (Cursor cursor = resolver.query(uri, columns, null, null,
                ContactsContract.Contacts.DISPLAY_NAME_PRIMARY + " ASC")) {
            while (cursor != null && cursor.moveToNext() && out.length() < 50) {
                String id = text(cursor, 0);
                out.put(new JSONObject()
                        .put("display_name", text(cursor, 1))
                        .put("phones", phones(resolver, id))
                        .put("emails", emails(resolver, id)));
            }
        }
        return out;
    }

    private static JSONArray phones(ContentResolver resolver, String contactId) throws JSONException {
        JSONArray out = new JSONArray();
        String[] columns = {
                ContactsContract.CommonDataKinds.Phone.NUMBER,
                ContactsContract.CommonDataKinds.Phone.TYPE,
                ContactsContract.CommonDataKinds.Phone.LABEL,
        };
        try (Cursor cursor = resolver.query(ContactsContract.CommonDataKinds.Phone.CONTENT_URI, columns,
                ContactsContract.CommonDataKinds.Phone.CONTACT_ID + " = ?", new String[]{contactId}, null)) {
            while (cursor != null && cursor.moveToNext()) {
                CharSequence label = ContactsContract.CommonDataKinds.Phone.getTypeLabel(
                        app.getResources(), cursor.getInt(1), cursor.getString(2));
                out.put(new JSONObject().put("number", text(cursor, 0)).put("label", label.toString()));
            }
        }
        return out;
    }

    private static JSONArray emails(ContentResolver resolver, String contactId) {
        JSONArray out = new JSONArray();
        try (Cursor cursor = resolver.query(ContactsContract.CommonDataKinds.Email.CONTENT_URI,
                new String[]{ContactsContract.CommonDataKinds.Email.ADDRESS},
                ContactsContract.CommonDataKinds.Email.CONTACT_ID + " = ?", new String[]{contactId}, null)) {
            while (cursor != null && cursor.moveToNext()) {
                out.put(text(cursor, 0));
            }
        }
        return out;
    }

    private static boolean locationEnabled() {
        LocationManager manager = app.getSystemService(LocationManager.class);
        if (manager == null) {
            return false;
        }
        return Build.VERSION.SDK_INT >= 28
                ? manager.isLocationEnabled()
                : !manager.getProviders(true).isEmpty();
    }

    @SuppressWarnings("MissingPermission")
    private static JSONObject location() throws Exception {
        LocationManager manager = app.getSystemService(LocationManager.class);
        Location best = null;
        for (String provider : manager.getProviders(true)) {
            try {
                Location found = manager.getLastKnownLocation(provider);
                if (found != null && (best == null || found.getTime() > best.getTime())) {
                    best = found;
                }
            } catch (SecurityException coarseOnly) {
            }
        }
        if (best == null && Build.VERSION.SDK_INT >= 30
                && Looper.myLooper() != Looper.getMainLooper()) {
            CountDownLatch latch = new CountDownLatch(1);
            AtomicReference<Location> fix = new AtomicReference<>();
            CancellationSignal cancel = new CancellationSignal();
            manager.getCurrentLocation(LocationManager.NETWORK_PROVIDER, cancel, app.getMainExecutor(), found -> {
                fix.set(found);
                latch.countDown();
            });
            if (!latch.await(15, TimeUnit.SECONDS)) {
                cancel.cancel();
            }
            best = fix.get();
        }
        if (best == null) {
            throw new IllegalStateException("No position available yet");
        }
        return new JSONObject()
                .put("latitude", best.getLatitude())
                .put("longitude", best.getLongitude())
                .put("altitude", best.getAltitude())
                .put("accuracy", best.getAccuracy());
    }

    private static boolean photoToJpeg(String from, String to) throws IOException {
        Bitmap photo = ImageDecoder.decodeBitmap(ImageDecoder.createSource(new File(from)), (decoder, info, source) -> {
            int longest = Math.max(info.getSize().getWidth(), info.getSize().getHeight());
            decoder.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
            decoder.setTargetSampleSize(Math.max(1, longest / LONGEST_PHOTO));
        });
        try (OutputStream out = new FileOutputStream(to)) {
            return photo.compress(Bitmap.CompressFormat.JPEG, 92, out);
        } finally {
            photo.recycle();
        }
    }

    private static int heat() {
        PowerManager power = app.getSystemService(PowerManager.class);
        int status = power == null ? PowerManager.THERMAL_STATUS_NONE : power.getCurrentThermalStatus();
        if (status >= PowerManager.THERMAL_STATUS_SEVERE) {
            return 2;
        }
        return status == PowerManager.THERMAL_STATUS_MODERATE ? 1 : 0;
    }

    private static JSONObject battery() throws JSONException {
        Intent status = app.registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
        int level = -1;
        String state = "Unknown";
        if (status != null) {
            int raw = status.getIntExtra(BatteryManager.EXTRA_LEVEL, -1);
            int scale = status.getIntExtra(BatteryManager.EXTRA_SCALE, -1);
            if (raw >= 0 && scale > 0) {
                level = Math.round(raw * 100f / scale);
            }
            switch (status.getIntExtra(BatteryManager.EXTRA_STATUS, -1)) {
                case BatteryManager.BATTERY_STATUS_CHARGING: state = "Charging"; break;
                case BatteryManager.BATTERY_STATUS_FULL: state = "Full"; break;
                case BatteryManager.BATTERY_STATUS_DISCHARGING:
                case BatteryManager.BATTERY_STATUS_NOT_CHARGING: state = "On battery"; break;
                default: break;
            }
        }
        PowerManager power = app.getSystemService(PowerManager.class);
        return new JSONObject()
                .put("level", level)
                .put("state", state)
                .put("saver", power != null && power.isPowerSaveMode());
    }

    private static String connectivity() {
        ConnectivityManager manager = app.getSystemService(ConnectivityManager.class);
        NetworkCapabilities network =
                manager == null ? null : manager.getNetworkCapabilities(manager.getActiveNetwork());
        if (network == null) {
            return "Offline";
        }
        if (network.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)) {
            return "Wi-Fi";
        }
        return network.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) ? "Cellular" : "Online";
    }

    private static String clipboardText() {
        ClipboardManager manager = app.getSystemService(ClipboardManager.class);
        ClipData clip = manager == null ? null : manager.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) {
            return null;
        }
        CharSequence value = clip.getItemAt(0).coerceToText(app);
        return value == null ? null : value.toString();
    }
}
