package com.mfhapps.orryn;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.GestureDescription;
import android.app.KeyguardManager;
import android.content.ClipData;
import android.content.ComponentName;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.Bitmap;
import android.graphics.Path;
import android.graphics.PointF;
import android.graphics.Rect;
import android.hardware.HardwareBuffer;
import android.net.Uri;
import android.os.Bundle;
import android.os.Environment;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.provider.MediaStore;
import android.provider.Settings;
import android.view.Display;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;

public final class OrrynControlService extends AccessibilityService {
    private static final int MOST_ITEMS = 70;
    private static final int DEEPEST = 60;
    private static final int LONGEST_LABEL = 140;
    private static final long QUIET_MS = 300;
    private static final long SETTLE_MS = 3_000;
    private static final long OPEN_MS = 10_000;
    private static final long UNLOCK_MS = 60_000;
    private static final long CONNECT_MS = 4_000;
    private static final long TOUCH_MS = 60;
    private static final long HOLD_MS = 700;
    private static final long SWIPE_MS = 300;
    private static final long DRAG_MS = 700;
    private static final long PICTURE_MS = 5_000;
    private static final long AGAIN_MS = 1_000;
    private static final String SYSTEM = "com.android.systemui";
    private static final String SHADE = "android.shade";

    private static volatile OrrynControlService live;
    private static volatile long changed;

    private final List<AccessibilityNodeInfo> seen = new ArrayList<>();
    private OrrynOverlay overlay;
    private boolean shade;

    static boolean allowed(Context context) {
        if (live != null) {
            return true;
        }
        String enabled = Settings.Secure.getString(context.getContentResolver(),
                Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES);
        ComponentName own = new ComponentName(context, OrrynControlService.class);
        boolean listed = false;
        for (String name : (enabled == null ? "" : enabled).split(":")) {
            listed |= own.equals(ComponentName.unflattenFromString(name));
        }
        if (!listed) {
            return false;
        }
        if (Looper.myLooper() == Looper.getMainLooper()) {
            return true;
        }
        long end = SystemClock.uptimeMillis() + CONNECT_MS;
        while (live == null && SystemClock.uptimeMillis() < end) {
            SystemClock.sleep(100);
        }
        return live != null;
    }

    private static OrrynControlService get() {
        OrrynControlService service = live;
        if (service == null) {
            throw new IllegalStateException("Control other apps is switched off for Orryn");
        }
        return service;
    }

    @Override
    protected void onServiceConnected() {
        overlay = new OrrynOverlay(this);
        live = this;
    }

    @Override
    public void onAccessibilityEvent(AccessibilityEvent event) {
        changed = SystemClock.uptimeMillis();
    }

    @Override
    public void onInterrupt() {}

    @Override
    public boolean onUnbind(Intent intent) {
        live = null;
        return super.onUnbind(intent);
    }

    @Override
    public void onDestroy() {
        live = null;
        super.onDestroy();
    }

    static boolean global(int action) {
        return live != null && live.performGlobalAction(action);
    }

    static synchronized JSONObject open(String app, String link) throws JSONException {
        OrrynControlService service = get();
        service.launch(app, link);
        return service.read();
    }

    static synchronized JSONObject look() throws JSONException {
        return get().read();
    }

    static synchronized JSONObject tap(String app, int item, String label, String how)
            throws JSONException {
        OrrynControlService service = get();
        service.ensure(app);
        AccessibilityNodeInfo node = service.item(item);
        if (!describe(node).equals(label)) {
            throw new IllegalStateException("The screen changed before the tap");
        }
        boolean menu = how.equals("menu");
        AccessibilityNodeInfo target = node;
        while (target != null && !(menu ? target.isLongClickable() : target.isClickable())) {
            target = target.getParent();
        }
        boolean plain = how.equals("press") || menu;
        if (!plain || target == null || !target.performAction(menu
                ? AccessibilityNodeInfo.ACTION_LONG_CLICK : AccessibilityNodeInfo.ACTION_CLICK)) {
            service.touch(node, how);
        }
        SystemClock.sleep(250);
        return service.read();
    }

    static synchronized JSONObject type(String app, int item, String text) throws JSONException {
        OrrynControlService service = get();
        service.ensure(app);
        AccessibilityNodeInfo node = service.item(item);
        if (node.isPassword()) {
            throw new IllegalStateException("Orryn does not type into password fields");
        }
        if (!node.isEditable()) {
            throw new IllegalStateException("That item is not a text field");
        }
        node.performAction(AccessibilityNodeInfo.ACTION_FOCUS);
        Bundle value = new Bundle();
        value.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text);
        if (!node.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, value)) {
            throw new IllegalStateException("That field did not accept the text");
        }
        SystemClock.sleep(250);
        return service.read();
    }

    static synchronized boolean insert(String text) {
        AccessibilityNodeInfo node = get().findFocus(AccessibilityNodeInfo.FOCUS_INPUT);
        if (node == null || !node.isEditable() || node.isPassword()) {
            return false;
        }
        CharSequence before = node.isShowingHintText() ? null : node.getText();
        String start = before == null || before.length() == 0 ? "" : before + " ";
        Bundle value = new Bundle();
        value.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, start + text);
        return node.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, value);
    }

    static synchronized JSONObject press(String app, String key) throws JSONException {
        OrrynControlService service = get();
        service.ensure(app);
        boolean done;
        switch (key) {
            case "back":
                done = service.performGlobalAction(GLOBAL_ACTION_BACK);
                break;
            case "enter": {
                AccessibilityNodeInfo focused =
                        service.findFocus(AccessibilityNodeInfo.FOCUS_INPUT);
                done = focused != null && focused.performAction(
                        AccessibilityNodeInfo.AccessibilityAction.ACTION_IME_ENTER.getId());
                break;
            }
            case "scroll_down":
            case "scroll_up": {
                AccessibilityNodeInfo list = largest(service.top(), 0);
                done = list != null && list.performAction(key.equals("scroll_down")
                        ? AccessibilityNodeInfo.ACTION_SCROLL_FORWARD
                        : AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD);
                break;
            }
            default:
                throw new IllegalArgumentException("That key is not supported");
        }
        if (!done) {
            throw new IllegalStateException("That did nothing on this screen");
        }
        SystemClock.sleep(250);
        return service.read();
    }

    static synchronized JSONObject act(String app, JSONObject act) throws JSONException {
        OrrynControlService service = get();
        String op = act.getString("op");
        if (op.equals("go")) {
            service.go(act.getString("to"));
        } else {
            if (!app.isEmpty()) {
                service.ensure(app);
            }
            service.act(app, op, act);
        }
        SystemClock.sleep(250);
        return service.read();
    }

    static synchronized boolean picture(String app, String path) throws IOException {
        OrrynControlService service = get();
        if (app.isEmpty()) {
            service.unlocked();
        } else {
            service.ensure(app);
        }
        service.overlay.hidden(true);
        OrrynAssist.hidden(true);
        try {
            SystemClock.sleep(80);
            service.capture(path);
        } finally {
            OrrynAssist.hidden(false);
            service.overlay.hidden(false);
        }
        return true;
    }

    static JSONObject keep(String from, String name) throws IOException, JSONException {
        String folder = Environment.DIRECTORY_PICTURES + "/Screenshots";
        ContentResolver files = get().getContentResolver();
        ContentValues about = new ContentValues();
        about.put(MediaStore.Images.Media.DISPLAY_NAME, name);
        about.put(MediaStore.Images.Media.MIME_TYPE, name.endsWith(".jpg") ? "image/jpeg" : "image/png");
        about.put(MediaStore.Images.Media.RELATIVE_PATH, folder);
        about.put(MediaStore.Images.Media.IS_PENDING, 1);
        Uri place = files.insert(
                MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY), about);
        if (place == null) {
            throw new IOException("There is no room for it on the phone");
        }
        try (OutputStream out = files.openOutputStream(place)) {
            Files.copy(Paths.get(from), out);
        } catch (IOException problem) {
            files.delete(place, null, null);
            throw problem;
        }
        about.clear();
        about.put(MediaStore.Images.Media.IS_PENDING, 0);
        files.update(place, about, null, null);
        return new JSONObject().put("link", place.toString()).put("place", folder + "/" + name);
    }

    static synchronized JSONObject hand(String app, String link) throws JSONException {
        OrrynControlService service = get();
        service.unlocked();
        Uri picture = Uri.parse(link);
        Intent intent = new Intent(Intent.ACTION_SEND)
                .setType(service.getContentResolver().getType(picture))
                .putExtra(Intent.EXTRA_STREAM, picture)
                .setPackage(app)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_GRANT_READ_URI_PERMISSION);
        intent.setClipData(ClipData.newRawUri(null, picture));
        PackageManager apps = service.getPackageManager();
        ResolveInfo taker = null;
        for (ResolveInfo one : apps.queryIntentActivities(intent, 0)) {
            CharSequence name = one.activityInfo.applicationInfo.loadLabel(apps);
            if (taker == null || name.equals(one.loadLabel(apps))) {
                taker = one;
            }
        }
        if (taker == null) {
            throw new IllegalStateException("That app does not take pictures from other apps");
        }
        service.startActivity(intent.setClassName(app, taker.activityInfo.name));
        service.await(app);
        service.settle();
        return service.read();
    }

    static JSONObject aim(JSONArray place) throws JSONException {
        OrrynControlService service = get();
        float dot = service.getResources().getDisplayMetrics().density;
        Rect room = service.room();
        PointF from = service.point(place.getDouble(0), place.getDouble(1));
        PointF size = service.point(place.getDouble(2), place.getDouble(3));
        return new JSONObject().put("display", 0)
                .put("area", new JSONArray().put(from.x / dot).put(from.y / dot).put(size.x / dot).put(size.y / dot))
                .put("room", new JSONArray().put(room.width() / dot).put(room.height() / dot));
    }

    static boolean show() {
        OrrynControlService service = live;
        if (service != null) {
            service.overlay.refresh();
        }
        return service != null;
    }

    static boolean busy() {
        OrrynControlService service = live;
        return service != null && service.overlay.busy();
    }

    private Rect room() {
        return getSystemService(WindowManager.class).getMaximumWindowMetrics().getBounds();
    }

    private PointF point(double x, double y) {
        Rect room = room();
        return new PointF((float) (room.width() * x / 1000), (float) (room.height() * y / 1000));
    }

    private JSONArray place(AccessibilityNodeInfo node, Rect room) {
        Rect place = new Rect();
        node.getBoundsInScreen(place);
        return new JSONArray()
                .put(place.left * 1000 / room.width()).put(place.top * 1000 / room.height())
                .put(place.width() * 1000 / room.width()).put(place.height() * 1000 / room.height());
    }

    private void go(String to) {
        unlocked();
        int action;
        switch (to) {
            case "back":
                action = GLOBAL_ACTION_BACK;
                break;
            case "home":
                action = GLOBAL_ACTION_HOME;
                break;
            case "recent apps":
                action = GLOBAL_ACTION_RECENTS;
                break;
            case "notifications":
                action = GLOBAL_ACTION_NOTIFICATIONS;
                break;
            case "quick settings":
                action = GLOBAL_ACTION_QUICK_SETTINGS;
                break;
            default:
                throw new IllegalArgumentException("There is no such place");
        }
        shade = action == GLOBAL_ACTION_NOTIFICATIONS || action == GLOBAL_ACTION_QUICK_SETTINGS;
        if (!performGlobalAction(action)) {
            throw new IllegalStateException("That did nothing on this phone");
        }
        long end = SystemClock.uptimeMillis() + SETTLE_MS;
        while (shade && !front().equals(SYSTEM) && SystemClock.uptimeMillis() < end) {
            SystemClock.sleep(100);
        }
    }

    private void act(String app, String op, JSONObject act) throws JSONException {
        double x = act.optDouble("x", 500);
        double y = act.optDouble("y", 500);
        switch (op) {
            case "look":
                return;
            case "touch":
                press(app, point(x, y), act.getString("how"));
                return;
            case "write":
                write(act.getString("text"));
                return;
            case "scroll":
                scroll(app, x, y, act.getString("way"));
                return;
            case "swipe":
                swipe(app, x, y, act.getString("way"), 300);
                return;
            case "drag":
                drag(app, point(x, y), point(act.getDouble("to_x"), act.getDouble("to_y")));
                return;
            case "zoom":
                zoom(app, point(x, y), act.getBoolean("closer"));
                return;
            default:
                throw new IllegalArgumentException("A phone has no such step");
        }
    }

    private void write(String text) {
        AccessibilityNodeInfo node = findFocus(AccessibilityNodeInfo.FOCUS_INPUT);
        if (node == null || !node.isEditable()) {
            throw new IllegalStateException("No field is in use. Tap one first");
        }
        if (node.isPassword()) {
            throw new IllegalStateException("Orryn does not type into password fields");
        }
        CharSequence held = node.isShowingHintText() ? null : node.getText();
        String before = held == null ? "" : held.toString();
        int start = node.getTextSelectionStart();
        int end = node.getTextSelectionEnd();
        boolean known = start >= 0 && end >= start && end <= before.length();
        String whole = known ? before.substring(0, start) + text + before.substring(end) : before + text;
        Bundle value = new Bundle();
        value.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, whole);
        if (!node.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, value)) {
            throw new IllegalStateException("That field did not accept the text");
        }
    }

    private AccessibilityNodeInfo shown(String app) {
        if (!app.isEmpty()) {
            return top();
        }
        for (AccessibilityWindowInfo window : getWindows()) {
            AccessibilityNodeInfo root = window.getType() == AccessibilityWindowInfo.TYPE_APPLICATION
                    ? window.getRoot() : null;
            if (root != null && !getPackageName().contentEquals(root.getPackageName())) {
                return root;
            }
        }
        throw new IllegalStateException("No other app is on the screen");
    }

    private static AccessibilityNodeInfo rolling(AccessibilityNodeInfo node, int x, int y, int action,
            int depth) {
        Rect place = new Rect();
        if (node == null || depth > DEEPEST || !node.isVisibleToUser()) {
            return null;
        }
        node.getBoundsInScreen(place);
        if (!place.contains(x, y)) {
            return null;
        }
        for (int at = node.getChildCount() - 1; at >= 0; at--) {
            AccessibilityNodeInfo found = rolling(node.getChild(at), x, y, action, depth + 1);
            if (found != null) {
                return found;
            }
        }
        for (AccessibilityNodeInfo.AccessibilityAction known : node.getActionList()) {
            if (known.getId() == action) {
                return node;
            }
        }
        return null;
    }

    private void scroll(String app, double x, double y, String way) {
        AccessibilityNodeInfo root = shown(app);
        PointF at = point(x, y);
        int action;
        String finger;
        switch (way) {
            case "up":
                action = AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_UP.getId();
                finger = "down";
                break;
            case "left":
                action = AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_LEFT.getId();
                finger = "right";
                break;
            case "right":
                action = AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_RIGHT.getId();
                finger = "left";
                break;
            default:
                action = AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_DOWN.getId();
                finger = "up";
                break;
        }
        AccessibilityNodeInfo list = rolling(root, (int) at.x, (int) at.y, action, 0);
        if (list != null && list.performAction(action)) {
            return;
        }
        boolean vertical = way.equals("up") || way.equals("down");
        AccessibilityNodeInfo whole = vertical ? largest(root, 0) : null;
        if (whole != null && whole.performAction(way.equals("down")
                ? AccessibilityNodeInfo.ACTION_SCROLL_FORWARD
                : AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD)) {
            return;
        }
        if (app.isEmpty()) {
            throw new IllegalStateException("Nothing here can be scrolled");
        }
        swipe(app, x, y, finger, 260);
    }

    private void swipe(String app, double x, double y, String way, int far) {
        int across = way.equals("left") ? -1 : way.equals("right") ? 1 : 0;
        int down = way.equals("up") ? -1 : way.equals("down") ? 1 : 0;
        PointF from = point(inside(x - across * far), inside(y - down * far));
        PointF to = point(inside(x + across * far), inside(y + down * far));
        belongs(app, point(x, y));
        Path path = new Path();
        path.moveTo(from.x, from.y);
        path.lineTo(to.x, to.y);
        play(new GestureDescription.StrokeDescription(path, 0, SWIPE_MS));
    }

    private static double inside(double share) {
        return Math.max(60, Math.min(940, share));
    }

    private void drag(String app, PointF from, PointF to) {
        belongs(app, from);
        Path rest = new Path();
        rest.moveTo(from.x, from.y);
        Path move = new Path();
        move.moveTo(from.x, from.y);
        move.lineTo(to.x, to.y);
        Path end = new Path();
        end.moveTo(to.x, to.y);
        GestureDescription.StrokeDescription held =
                new GestureDescription.StrokeDescription(rest, 0, HOLD_MS, true);
        GestureDescription.StrokeDescription moved = held.continueStroke(move, 0, DRAG_MS, true);
        play(held);
        play(moved);
        play(moved.continueStroke(end, 0, SWIPE_MS, false));
    }

    private void zoom(String app, PointF middle, boolean closer) {
        belongs(app, middle);
        float near = room().width() * 0.06f;
        float far = room().width() * 0.3f;
        GestureDescription.StrokeDescription[] fingers = new GestureDescription.StrokeDescription[2];
        for (int at = 0; at < 2; at++) {
            int side = at == 0 ? -1 : 1;
            Path path = new Path();
            path.moveTo(middle.x + side * (closer ? near : far), middle.y);
            path.lineTo(middle.x + side * (closer ? far : near), middle.y);
            fingers[at] = new GestureDescription.StrokeDescription(path, 0, SWIPE_MS);
        }
        play(fingers);
    }

    private void press(String app, PointF at, String how) {
        belongs(app, at);
        Path path = new Path();
        path.moveTo(at.x, at.y);
        if (how.equals("double")) {
            play(new GestureDescription.StrokeDescription(path, 0, TOUCH_MS),
                    new GestureDescription.StrokeDescription(path, TOUCH_MS * 3, TOUCH_MS));
        } else {
            play(new GestureDescription.StrokeDescription(path, 0,
                    how.equals("menu") ? HOLD_MS : TOUCH_MS));
        }
    }

    private void belongs(String app, PointF at) {
        for (AccessibilityWindowInfo window : getWindows()) {
            Rect place = new Rect();
            window.getBoundsInScreen(place);
            if (window.getType() == AccessibilityWindowInfo.TYPE_ACCESSIBILITY_OVERLAY
                    || !place.contains((int) at.x, (int) at.y)) {
                continue;
            }
            if (window.getType() == AccessibilityWindowInfo.TYPE_INPUT_METHOD) {
                throw new IllegalStateException("The keyboard covers that place. Go back first to close it");
            }
            AccessibilityNodeInfo root = window.getRoot();
            CharSequence owner = root == null ? null : root.getPackageName();
            String name = app.equals(SHADE) ? SYSTEM : app;
            if (owner == null || !name.contentEquals(owner)) {
                throw new IllegalStateException("Something else covers that place");
            }
            return;
        }
        throw new IllegalStateException("Nothing is at that place");
    }

    private void play(GestureDescription.StrokeDescription... strokes) {
        GestureDescription.Builder gesture = new GestureDescription.Builder();
        long length = 0;
        for (GestureDescription.StrokeDescription stroke : strokes) {
            gesture.addStroke(stroke);
            length = Math.max(length, stroke.getStartTime() + stroke.getDuration());
        }
        CountDownLatch over = new CountDownLatch(1);
        AtomicBoolean done = new AtomicBoolean();
        overlay.playing(true);
        try {
            boolean sent = dispatchGesture(gesture.build(), new GestureResultCallback() {
                @Override
                public void onCompleted(GestureDescription played) {
                    done.set(true);
                    over.countDown();
                }

                @Override
                public void onCancelled(GestureDescription played) {
                    over.countDown();
                }
            }, null);
            if (!sent || !over.await(length + 2_000, TimeUnit.MILLISECONDS) || !done.get()) {
                throw new IllegalStateException("The touch was interrupted");
            }
        } catch (InterruptedException stopped) {
            Thread.currentThread().interrupt();
        } finally {
            overlay.playing(false);
        }
    }

    private void capture(String path) throws IOException {
        Bitmap picture = shot();
        if (picture == null) {
            SystemClock.sleep(AGAIN_MS);
            picture = shot();
        }
        if (picture == null) {
            throw new IllegalStateException("The picture could not be taken");
        }
        try (OutputStream out = new FileOutputStream(path)) {
            picture.compress(Bitmap.CompressFormat.JPEG, 92, out);
        } finally {
            picture.recycle();
        }
    }

    private Bitmap shot() {
        CountDownLatch over = new CountDownLatch(1);
        AtomicReference<Bitmap> taken = new AtomicReference<>();
        takeScreenshot(Display.DEFAULT_DISPLAY, Runnable::run, new TakeScreenshotCallback() {
            @Override
            public void onSuccess(ScreenshotResult result) {
                try (HardwareBuffer buffer = result.getHardwareBuffer()) {
                    Bitmap shown = Bitmap.wrapHardwareBuffer(buffer, result.getColorSpace());
                    taken.set(shown == null ? null : shown.copy(Bitmap.Config.ARGB_8888, false));
                } finally {
                    over.countDown();
                }
            }

            @Override
            public void onFailure(int code) {
                over.countDown();
            }
        });
        try {
            over.await(PICTURE_MS, TimeUnit.MILLISECONDS);
        } catch (InterruptedException stopped) {
            Thread.currentThread().interrupt();
        }
        return taken.get();
    }

    private AccessibilityNodeInfo top() {
        if (overlay.writing()) {
            for (AccessibilityWindowInfo window : getWindows()) {
                if (window.getType() == AccessibilityWindowInfo.TYPE_APPLICATION) {
                    return window.getRoot();
                }
            }
        }
        return getRootInActiveWindow();
    }

    private String front() {
        AccessibilityNodeInfo root = top();
        CharSequence name = root == null ? null : root.getPackageName();
        return name == null ? "" : name.toString();
    }

    private void await(String app) {
        long end = SystemClock.uptimeMillis() + OPEN_MS;
        while (!front().equals(app)) {
            if (SystemClock.uptimeMillis() > end) {
                throw new IllegalStateException("The app did not open");
            }
            SystemClock.sleep(150);
        }
    }

    private void unlocked() {
        PowerManager power = getSystemService(PowerManager.class);
        KeyguardManager lock = getSystemService(KeyguardManager.class);
        long end = SystemClock.uptimeMillis() + UNLOCK_MS;
        while (!power.isInteractive() || lock.isKeyguardLocked()) {
            if (SystemClock.uptimeMillis() > end) {
                throw new IllegalStateException(
                        "The phone is locked. The user has to unlock it and ask again");
            }
            SystemClock.sleep(300);
        }
    }

    private void launch(String app, String link) {
        unlocked();
        Intent intent = link.isEmpty()
                ? getPackageManager().getLaunchIntentForPackage(app)
                : new Intent(Intent.ACTION_VIEW, Uri.parse(link)).setPackage(app);
        if (intent == null || intent.resolveActivity(getPackageManager()) == null) {
            throw new IllegalStateException(link.isEmpty()
                    ? "That app cannot be opened" : "That app does not open links");
        }
        startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        await(app);
        settle();
    }

    private void ensure(String app) {
        String now = front();
        if (app.equals(SHADE)) {
            if (!shade || !now.equals(SYSTEM)) {
                throw new IllegalStateException("That panel was closed. Open it again");
            }
            return;
        }
        if (now.equals(SYSTEM)) {
            performGlobalAction(GLOBAL_ACTION_DISMISS_NOTIFICATION_SHADE);
        }
        long end = SystemClock.uptimeMillis() + SETTLE_MS;
        while ((now.isEmpty() || now.equals(SYSTEM))
                && SystemClock.uptimeMillis() < end) {
            SystemClock.sleep(150);
            now = front();
        }
        if (now.equals(app)) {
            return;
        }
        if (!now.equals(getPackageName())) {
            throw new IllegalStateException("A different app is on the screen now");
        }
        launch(app, "");
    }

    private AccessibilityNodeInfo item(int number) {
        if (number < 1 || number > seen.size()) {
            throw new IllegalArgumentException("There is no item " + number + " on this screen");
        }
        AccessibilityNodeInfo node = seen.get(number - 1);
        if (!node.refresh() || !node.isVisibleToUser()) {
            throw new IllegalStateException(
                    "The screen changed before that step");
        }
        return node;
    }

    private void settle() {
        long end = SystemClock.uptimeMillis() + SETTLE_MS;
        while (SystemClock.uptimeMillis() < end
                && SystemClock.uptimeMillis() - changed < QUIET_MS) {
            SystemClock.sleep(40);
        }
    }

    private void touch(AccessibilityNodeInfo node, String how) {
        Rect place = new Rect();
        node.getBoundsInScreen(place);
        if (place.isEmpty()) {
            throw new IllegalStateException("That item cannot be tapped");
        }
        press(front().equals(SYSTEM) ? SHADE : front(),
                new PointF(place.exactCenterX(), place.exactCenterY()), how);
    }

    private JSONObject read() throws JSONException {
        settle();
        AccessibilityNodeInfo root = top();
        for (int tries = 0; root == null && tries < 20; tries++) {
            SystemClock.sleep(150);
            root = top();
        }
        if (root == null || root.getPackageName() == null) {
            throw new IllegalStateException("The screen could not be read");
        }
        seen.clear();
        JSONArray items = new JSONArray();
        collect(root, items, room(), false, 0);
        String app = root.getPackageName().toString();
        shade &= app.equals(SYSTEM);
        return new JSONObject()
                .put("id", shade ? SHADE : app)
                .put("name", shade ? "Notifications" : OrrynBridge.appLabel(app))
                .put("items", items);
    }

    private static boolean acts(AccessibilityNodeInfo node) {
        return node.isClickable() || node.isEditable() || node.isCheckable();
    }

    private static String clean(CharSequence text) {
        if (text == null) {
            return "";
        }
        String line = text.toString().replaceAll("\\s+", " ").trim();
        return line.length() > LONGEST_LABEL ? line.substring(0, LONGEST_LABEL) : line;
    }

    private static String own(AccessibilityNodeInfo node) {
        String described = clean(node.getContentDescription());
        if (node.isPassword()) {
            return described.isEmpty() ? "Password" : described;
        }
        if (node.isEditable()) {
            return described.isEmpty() ? clean(node.getHintText()) : described;
        }
        String text = clean(node.getText());
        return text.isEmpty() ? described : text;
    }

    private static void inner(AccessibilityNodeInfo node, StringBuilder label, int depth) {
        for (int at = 0; at < node.getChildCount(); at++) {
            AccessibilityNodeInfo child = node.getChild(at);
            if (child == null || !child.isVisibleToUser() || acts(child)
                    || depth > 12 || label.length() > LONGEST_LABEL) {
                continue;
            }
            String text = own(child);
            if (!text.isEmpty() && label.indexOf(text) < 0) {
                label.append(label.length() == 0 ? "" : ", ").append(text);
            }
            inner(child, label, depth + 1);
        }
    }

    private static String describe(AccessibilityNodeInfo node) {
        StringBuilder label = new StringBuilder(own(node));
        if (acts(node) && !node.isEditable()) {
            inner(node, label, 0);
        }
        return clean(label);
    }

    private void collect(AccessibilityNodeInfo node, JSONArray items, Rect room, boolean inside,
            int depth) throws JSONException {
        if (node == null || !node.isVisibleToUser() || depth > DEEPEST
                || items.length() >= MOST_ITEMS) {
            return;
        }
        boolean acts = acts(node);
        String label = describe(node);
        if (acts || !inside && !label.isEmpty()) {
            boolean secret = node.isPassword();
            String value = node.isEditable() && !secret && !node.isShowingHintText()
                    ? clean(node.getText()) : "";
            CharSequence kind = node.getClassName();
            String type = kind == null ? "" : kind.toString();
            CharSequence tag = node.getViewIdResourceName();
            seen.add(node);
            items.put(new JSONObject()
                    .put("kind", secret ? "password" : node.isEditable() ? "field"
                            : node.isCheckable() ? (node.isChecked() ? "on" : "off")
                            : node.isClickable() ? "button" : "text")
                    .put("label", label)
                    .put("value", value)
                    .put("tap", acts)
                    .put("edit", node.isEditable() && !secret)
                    .put("tag", tag == null ? type : tag.toString())
                    .put("place", place(node, room)));
        }
        for (int at = 0; at < node.getChildCount(); at++) {
            collect(node.getChild(at), items, room, inside || acts, depth + 1);
        }
    }

    private static AccessibilityNodeInfo largest(AccessibilityNodeInfo node, int depth) {
        if (node == null || depth > DEEPEST || !node.isVisibleToUser()) {
            return null;
        }
        AccessibilityNodeInfo best = node.isScrollable() ? node : null;
        for (int at = 0; at < node.getChildCount(); at++) {
            AccessibilityNodeInfo found = largest(node.getChild(at), depth + 1);
            if (found != null && (best == null || area(found) > area(best))) {
                best = found;
            }
        }
        return best;
    }

    private static long area(AccessibilityNodeInfo node) {
        Rect place = new Rect();
        node.getBoundsInScreen(place);
        return (long) place.width() * place.height();
    }
}
