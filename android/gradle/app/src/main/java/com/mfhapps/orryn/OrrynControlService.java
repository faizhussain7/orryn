package com.mfhapps.orryn;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.GestureDescription;
import android.app.KeyguardManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.graphics.Path;
import android.graphics.Rect;
import android.os.Bundle;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.provider.Settings;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.List;

public final class OrrynControlService extends AccessibilityService {
    private static final int MOST_ITEMS = 70;
    private static final int DEEPEST = 60;
    private static final int LONGEST_LABEL = 140;
    private static final long QUIET_MS = 450;
    private static final long SETTLE_MS = 3_000;
    private static final long OPEN_MS = 10_000;
    private static final long UNLOCK_MS = 60_000;
    private static final long CONNECT_MS = 4_000;
    private static final long TOUCH_MS = 60;
    private static final long HOLD_MS = 700;

    private static volatile OrrynControlService live;
    private static volatile long changed;

    private final List<AccessibilityNodeInfo> seen = new ArrayList<>();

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

    static synchronized JSONObject open(String app) throws JSONException {
        OrrynControlService service = get();
        service.launch(app);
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
        if (how.equals("pointer") || target == null || !target.performAction(menu
                ? AccessibilityNodeInfo.ACTION_LONG_CLICK : AccessibilityNodeInfo.ACTION_CLICK)) {
            service.touch(node, menu ? HOLD_MS : TOUCH_MS);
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
                AccessibilityNodeInfo list = largest(service.getRootInActiveWindow(), 0);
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

    private String front() {
        AccessibilityNodeInfo root = getRootInActiveWindow();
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

    private void launch(String app) {
        unlocked();
        Intent intent = getPackageManager().getLaunchIntentForPackage(app);
        if (intent == null) {
            throw new IllegalStateException("That app cannot be opened");
        }
        startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        await(app);
        settle();
    }

    private void ensure(String app) {
        String now = front();
        if (now.equals("com.android.systemui")) {
            performGlobalAction(GLOBAL_ACTION_DISMISS_NOTIFICATION_SHADE);
        }
        long end = SystemClock.uptimeMillis() + SETTLE_MS;
        while ((now.isEmpty() || now.equals("com.android.systemui"))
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
        launch(app);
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
            SystemClock.sleep(80);
        }
    }

    private void touch(AccessibilityNodeInfo node, long length) {
        Rect place = new Rect();
        node.getBoundsInScreen(place);
        if (place.isEmpty()) {
            throw new IllegalStateException("That item cannot be tapped");
        }
        Path path = new Path();
        path.moveTo(place.exactCenterX(), place.exactCenterY());
        dispatchGesture(new GestureDescription.Builder()
                .addStroke(new GestureDescription.StrokeDescription(path, 0, length))
                .build(), null, null);
    }

    private JSONObject read() throws JSONException {
        settle();
        AccessibilityNodeInfo root = getRootInActiveWindow();
        for (int tries = 0; root == null && tries < 20; tries++) {
            SystemClock.sleep(150);
            root = getRootInActiveWindow();
        }
        if (root == null || root.getPackageName() == null) {
            throw new IllegalStateException("The screen could not be read");
        }
        seen.clear();
        JSONArray items = new JSONArray();
        collect(root, items, false, 0);
        String app = root.getPackageName().toString();
        return new JSONObject()
                .put("id", app)
                .put("name", OrrynBridge.appLabel(app))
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

    private void collect(AccessibilityNodeInfo node, JSONArray items, boolean inside, int depth)
            throws JSONException {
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
                    .put("tag", tag == null ? type : tag.toString()));
        }
        for (int at = 0; at < node.getChildCount(); at++) {
            collect(node.getChild(at), items, inside || acts, depth + 1);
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
