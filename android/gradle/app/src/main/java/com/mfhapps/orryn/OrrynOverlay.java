package com.mfhapps.orryn;

import android.accessibilityservice.AccessibilityService;
import android.animation.ValueAnimator;
import android.content.Intent;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Insets;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.InsetDrawable;
import android.graphics.drawable.RippleDrawable;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.text.Editable;
import android.text.InputType;
import android.text.StaticLayout;
import android.text.TextPaint;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.WindowMetrics;
import android.view.accessibility.AccessibilityWindowInfo;
import android.view.animation.PathInterpolator;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

final class OrrynOverlay {
    private static final int AMBER = 0xFFE5A446;
    private static final int INK = 0xFF181004;
    private static final int NIGHT = 0xFF0B0B0C;
    private static final int RAISED = 0xFF202022;
    private static final int KEY = 0xFF28282A;
    private static final int LINE = 0xFF3C3C3F;
    private static final int PAPER = 0xFFF2F2F0;
    private static final int QUIET = 0xFFB5B5B2;
    private static final int MUTED = 0xFF8F8F8C;
    private static final int BAR = 336;
    private static final int EDGE = 12;
    private static final float CORNER = 3.7f;
    private static final long REST_MS = 1_500;
    private static final long FLAGS_MS = 32;
    private static final int THROUGH = WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
            | WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE;
    private static final int WHOLE = WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN
            | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS;
    private static final long GLIDE_MS = 320;
    private static final long KEYS_MS = 250;
    private static final PathInterpolator IN = new PathInterpolator(0.16f, 1f, 0.3f, 1f);
    private static final PathInterpolator ALONG = new PathInterpolator(0.3f, 0f, 0.1f, 1f);
    private static final Typeface MEDIUM = Typeface.create("sans-serif-medium", Typeface.NORMAL);

    private final AccessibilityService service;
    private final WindowManager windows;
    private final float density;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Runnable again = this::follow;

    private volatile Bar bar;
    private Sky sky;
    private View card;
    private ValueAnimator glide;
    private long asked;
    private volatile long touched;
    private volatile long began;
    private volatile long ended = 1;

    static native String nativeShown();

    static native float[] nativePicture(float homeX, float homeY);

    static native float[] nativePlace(float[] free, float width, float height);

    static native void nativeMoved(float[] free, float width, float height, float x, float y);

    static native void nativeAsked(float x, float y, float width, float height);

    static native void nativeDo(String what);

    static native void nativeTell(String words);

    static native void nativeAnswer(long id, long code);

    OrrynOverlay(AccessibilityService service) {
        this.service = service;
        this.windows = service.getSystemService(WindowManager.class);
        this.density = service.getResources().getDisplayMetrics().density;
    }

    private int dp(float size) {
        return Math.round(size * density);
    }

    private void onMain(Runnable work) {
        CountDownLatch done = new CountDownLatch(1);
        main.post(() -> {
            try {
                work.run();
            } finally {
                done.countDown();
            }
        });
        try {
            done.await(2, TimeUnit.SECONDS);
        } catch (InterruptedException stopped) {
            Thread.currentThread().interrupt();
        }
    }

    void refresh() {
        main.removeCallbacks(again);
        main.post(again);
    }

    boolean busy() {
        long at = touched;
        return at > 0 && SystemClock.uptimeMillis() - at < REST_MS;
    }

    boolean writing() {
        Bar now = bar;
        return now != null && now.writing;
    }

    void playing(boolean on) {
        if (on) {
            ended = 0;
            began = SystemClock.uptimeMillis();
        }
        if (bar != null) {
            onMain(() -> {
                pass(bar, on);
                pass(card, on);
            });
            if (on) {
                SystemClock.sleep(FLAGS_MS);
            }
        }
        if (!on) {
            ended = SystemClock.uptimeMillis();
        }
    }

    void hidden(boolean on) {
        if (bar == null) {
            return;
        }
        onMain(() -> {
            for (View view : new View[] {bar, sky, card}) {
                if (view != null) {
                    view.setVisibility(on ? View.INVISIBLE : View.VISIBLE);
                }
            }
        });
    }

    private void pass(View view, boolean on) {
        if (view == null || !view.isAttachedToWindow()) {
            return;
        }
        WindowManager.LayoutParams place = (WindowManager.LayoutParams) view.getLayoutParams();
        int flag = WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE;
        place.flags = on ? place.flags | flag : place.flags & ~flag;
        windows.updateViewLayout(view, place);
    }

    private void touchedAt(long at) {
        boolean own = at >= began && (ended == 0 || at <= ended);
        if (!own) {
            touched = at;
        }
    }

    private void follow() {
        main.removeCallbacks(again);
        try {
            JSONObject now = new JSONObject(nativeShown());
            JSONObject shown = now.getJSONObject("shown");
            if (!now.isNull("wake")) {
                main.postDelayed(again, now.getLong("wake"));
            }
            if (shown.getString("mode").equals("rest")) {
                leave();
                return;
            }
            if (bar == null) {
                arrive();
            }
            bar.show(shown);
            sky.show(shown.optJSONObject("note"));
            ask(shown.optJSONObject("card"));
            settle(false);
        } catch (JSONException | WindowManager.BadTokenException refused) {
            leave();
        }
    }

    private WindowManager.LayoutParams window(int width, int height, int flags) {
        return new WindowManager.LayoutParams(width, height,
                WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY, flags, PixelFormat.TRANSLUCENT);
    }

    private WindowManager.LayoutParams whole(int width, int height, int flags) {
        WindowManager.LayoutParams place = window(width, height, flags | WHOLE);
        place.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        place.setFitInsetsTypes(0);
        return place;
    }

    private int wide() {
        return Math.min(dp(BAR), windows.getMaximumWindowMetrics().getBounds().width() - dp(EDGE * 2));
    }

    private void arrive() {
        touched = 0;
        Bar made = new Bar();
        WindowManager.LayoutParams top = whole(wide(), WindowManager.LayoutParams.WRAP_CONTENT,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
                        | WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL
                        | WindowManager.LayoutParams.FLAG_WATCH_OUTSIDE_TOUCH);
        top.gravity = Gravity.TOP | Gravity.LEFT;
        int[] place = place(made);
        top.x = place[0];
        top.y = place[1];
        windows.addView(made, top);
        bar = made;
        Sky above = new Sky();
        windows.addView(above, whole(WindowManager.LayoutParams.MATCH_PARENT,
                WindowManager.LayoutParams.MATCH_PARENT, THROUGH));
        sky = above;
        rise(made, top.y > windows.getMaximumWindowMetrics().getBounds().height() / 2 ? 16 : -16);
    }

    private float[] free() {
        WindowMetrics room = windows.getMaximumWindowMetrics();
        Insets edge = room.getWindowInsets().getInsetsIgnoringVisibility(
                WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
        Rect whole = room.getBounds();
        int side = dp(EDGE);
        int gap = dp(8);
        int low = Math.min(whole.height() - edge.bottom, keyboard(whole.height()));
        return new float[] {
            (edge.left + side) / density,
            (edge.top + gap) / density,
            (whole.width() - edge.left - edge.right - side * 2) / density,
            (low - edge.top - gap * 2) / density
        };
    }

    private int keyboard(int none) {
        if (!writing()) {
            return none;
        }
        for (AccessibilityWindowInfo window : service.getWindows()) {
            if (window.getType() == AccessibilityWindowInfo.TYPE_INPUT_METHOD) {
                Rect place = new Rect();
                window.getBoundsInScreen(place);
                return place.height() < none * 2 / 3 ? place.top : none;
            }
        }
        return none;
    }

    private void measure(View view) {
        view.measure(View.MeasureSpec.makeMeasureSpec(wide(), View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED));
    }

    private int[] place(Bar strip) {
        measure(strip);
        float[] at = nativePlace(free(), strip.getMeasuredWidth() / density, strip.getMeasuredHeight() / density);
        return new int[] {dp(at[0]), dp(at[1])};
    }

    private void settle(boolean jump) {
        Bar strip = bar;
        if (strip == null || strip.held || !strip.isAttachedToWindow()) {
            return;
        }
        int[] to = place(strip);
        if (glide != null && !jump && to[0] == strip.toX && to[1] == strip.toY) {
            return;
        }
        halt();
        WindowManager.LayoutParams now = (WindowManager.LayoutParams) strip.getLayoutParams();
        int fromX = now.x;
        int fromY = now.y;
        if (fromX == to[0] && fromY == to[1]) {
            return;
        }
        if (jump || !ValueAnimator.areAnimatorsEnabled()) {
            move(strip, to[0], to[1]);
            return;
        }
        strip.toX = to[0];
        strip.toY = to[1];
        ValueAnimator along = ValueAnimator.ofFloat(0, 1).setDuration(GLIDE_MS);
        along.setInterpolator(ALONG);
        along.addUpdateListener(step -> {
            float part = step.getAnimatedFraction();
            move(strip, Math.round(fromX + (to[0] - fromX) * part), Math.round(fromY + (to[1] - fromY) * part));
        });
        glide = along;
        along.start();
    }

    private void halt() {
        if (glide != null) {
            glide.cancel();
            glide = null;
        }
    }

    private void move(Bar strip, int x, int y) {
        if (!strip.isAttachedToWindow()) {
            return;
        }
        WindowManager.LayoutParams place = (WindowManager.LayoutParams) strip.getLayoutParams();
        place.x = x;
        place.y = y;
        windows.updateViewLayout(strip, place);
        if (sky != null) {
            sky.invalidate();
        }
    }

    private void leave() {
        halt();
        if (bar != null) {
            bar.write(false);
        }
        for (View view : new View[] {bar, sky, card}) {
            fade(view);
        }
        bar = null;
        sky = null;
        card = null;
        asked = 0;
    }

    private void rise(View view, int from) {
        view.setAlpha(0);
        view.setTranslationY(dp(from));
        view.animate().alpha(1).translationY(0).setDuration(300).setInterpolator(IN);
    }

    private void fade(View view) {
        if (view != null) {
            pass(view, true);
            view.animate().alpha(0).setDuration(140).withEndAction(() -> {
                if (view.isAttachedToWindow()) {
                    windows.removeViewImmediate(view);
                }
            });
        }
    }

    private void open() {
        Intent home = service.getPackageManager().getLaunchIntentForPackage(service.getPackageName());
        if (home != null) {
            service.startActivity(home.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        }
        nativeDo("close");
    }

    private void ask(JSONObject question) throws JSONException {
        long id = question == null ? 0 : question.getLong("id");
        if (id == asked && (card == null) == (question == null)) {
            return;
        }
        fade(card);
        card = null;
        asked = id;
        if (question == null) {
            return;
        }
        LinearLayout sheet = new LinearLayout(service);
        sheet.setOrientation(LinearLayout.VERTICAL);
        sheet.setPadding(dp(20), dp(20), dp(20), dp(20));
        sheet.setBackground(shape(NIGHT, 26, LINE));
        sheet.addView(words(question.getString("title"), 17, PAPER, true, 3));
        sheet.addView(words(question.getString("text"), 15, QUIET, false, 7), under(6));
        if (!question.getString("note").isEmpty()) {
            sheet.addView(words(question.getString("note"), 13, MUTED, false, 4), under(6));
        }
        sheet.addView(answers(question.getJSONArray("buttons"), id), under(18));
        WindowManager.LayoutParams place = whole(wide(), WindowManager.LayoutParams.WRAP_CONTENT,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE);
        place.gravity = Gravity.TOP | Gravity.CENTER_HORIZONTAL;
        place.y = height(sheet, question.optJSONArray("beside"));
        windows.addView(sheet, place);
        card = sheet;
        float left = (windows.getMaximumWindowMetrics().getBounds().width() - wide()) / 2f;
        nativeAsked(left / density, place.y / density, wide() / density, sheet.getMeasuredHeight() / density);
        rise(sheet, 24);
    }

    private int height(View sheet, JSONArray beside) throws JSONException {
        WindowMetrics room = windows.getMaximumWindowMetrics();
        Insets bars = room.getWindowInsets().getInsetsIgnoringVisibility(WindowInsets.Type.systemBars());
        measure(sheet);
        Rect whole = room.getBounds();
        int high = sheet.getMeasuredHeight();
        int low = whole.height() - bars.bottom - dp(16) - high;
        if (beside == null || dp((float) (beside.getDouble(1) + beside.getDouble(3))) + dp(EDGE) < low) {
            return low;
        }
        int above = dp((float) beside.getDouble(1)) - dp(20) - high;
        return above > bars.top + dp(16) ? above : low;
    }

    private LinearLayout answers(JSONArray buttons, long id) throws JSONException {
        LinearLayout made = new LinearLayout(service);
        boolean few = buttons.length() < 3;
        made.setOrientation(few ? LinearLayout.HORIZONTAL : LinearLayout.VERTICAL);
        for (int at = 0; at < buttons.length(); at++) {
            JSONObject button = buttons.getJSONObject(at);
            int gap = at == 0 ? 0 : 8;
            made.addView(answer(button, id, few), few ? half(gap) : under(gap));
        }
        return made;
    }

    private TextView answer(JSONObject button, long id, boolean few) throws JSONException {
        boolean main = button.getBoolean("main");
        long code = button.getLong("code");
        TextView made = key(button.getString("title"), main ? AMBER : KEY, main ? INK : PAPER, 14);
        made.setMaxLines(few ? 1 : 2);
        made.setMinHeight(dp(48));
        made.setOnClickListener(pressed -> {
            touched = 0;
            nativeAnswer(id, code);
        });
        return made;
    }

    private LinearLayout.LayoutParams under(int gap) {
        LinearLayout.LayoutParams place = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        place.topMargin = dp(gap);
        return place;
    }

    private LinearLayout.LayoutParams half(int gap) {
        LinearLayout.LayoutParams place =
                new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1);
        place.setMarginStart(dp(gap));
        return place;
    }

    private GradientDrawable shape(int ground, float radius, int edge) {
        GradientDrawable made = new GradientDrawable();
        made.setColor(ground);
        made.setCornerRadius(dp(radius));
        if (edge != 0) {
            made.setStroke(dp(1), edge);
        }
        return made;
    }

    private TextView words(String text, float size, int ink, boolean strong, int lines) {
        TextView made = new TextView(service);
        made.setText(text);
        made.setTextColor(ink);
        made.setTextSize(size);
        made.setMaxLines(lines);
        made.setEllipsize(TextUtils.TruncateAt.END);
        made.setTypeface(strong ? MEDIUM : Typeface.DEFAULT);
        return made;
    }

    private TextView key(String title, int ground, int ink, float radius) {
        TextView made = words(title, 15, ink, true, 1);
        made.setGravity(Gravity.CENTER);
        made.setPadding(dp(14), 0, dp(14), 0);
        made.setBackground(pill(ground, radius));
        return made;
    }

    private ImageView round(Runnable act) {
        ImageView made = new ImageView(service);
        made.setScaleType(ImageView.ScaleType.CENTER);
        made.setOnClickListener(pressed -> act.run());
        return made;
    }

    private RippleDrawable pill(int ground, float radius) {
        return new RippleDrawable(ColorStateList.valueOf(0x33FFFFFF), shape(ground, radius, 0), null);
    }

    private final class Bar extends LinearLayout {
        final Mark mark = new Mark();
        private final TextView title = words("", 15, PAPER, false, 1);
        private final TextView sub = words("", 14, QUIET, false, 2);
        private final TextView on = small("Carry on", KEY, PAPER, () -> nativeDo("on"));
        private final TextView undo = small("Undo", KEY, PAPER, () -> nativeDo("undo"));
        private final TextView open = small("Open", AMBER, INK, OrrynOverlay.this::open);
        private final ImageView talk = round(this::talk);
        private final ImageView end = round(this::end);
        private final LinearLayout both = new LinearLayout(service);
        private final LinearLayout row = new LinearLayout(service);
        private final EditText input = new EditText(service);
        private final ImageView lead = round(this::lead);
        private final InputMethodManager keys = service.getSystemService(InputMethodManager.class);
        private final Runnable watch = this::watch;
        private final int slop = ViewConfiguration.get(service).getScaledTouchSlop();
        private volatile boolean writing;
        private boolean done;
        private boolean talking;
        private boolean listening;
        private boolean mic;
        private boolean held;
        private float downX;
        private float downY;
        private int fromX;
        private int fromY;
        private int toX;
        private int toY;

        Bar() {
            super(service);
            setOrientation(VERTICAL);
            setBackground(shape(NIGHT, 24, LINE));
            LinearLayout line = new LinearLayout(service);
            line.setGravity(Gravity.CENTER_VERTICAL);
            line.setMinimumHeight(dp(48));
            line.setPadding(dp(16), 0, 0, 0);
            line.addView(mark, new LayoutParams(dp(24), dp(24)));
            both.setOrientation(VERTICAL);
            both.setPadding(0, dp(8), 0, dp(8));
            both.addView(title);
            both.addView(sub);
            both.setOnClickListener(pressed -> open());
            both.setClickable(false);
            LayoutParams middle = new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1);
            middle.setMarginStart(dp(12));
            middle.setMarginEnd(dp(8));
            line.addView(both, middle);
            for (View one : new View[] {on, undo, open}) {
                line.addView(one, new LayoutParams(LayoutParams.WRAP_CONTENT, dp(48)));
            }
            for (ImageView one : new ImageView[] {talk, end}) {
                one.setBackground(new InsetDrawable(pill(RAISED, 16), dp(8)));
                line.addView(one, new LayoutParams(dp(48), dp(48)));
            }
            talk.setImageTintList(ColorStateList.valueOf(QUIET));
            addView(line);
            addView(speak());
            setOnTouchListener((view, event) -> {
                if (event.getAction() == MotionEvent.ACTION_OUTSIDE && !writing) {
                    touchedAt(event.getDownTime());
                }
                return false;
            });
        }

        private View speak() {
            input.setBackground(shape(RAISED, 24, LINE));
            input.setTextColor(PAPER);
            input.setHintTextColor(QUIET);
            input.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
            input.setPadding(dp(16), dp(12), dp(16), dp(12));
            input.setMinHeight(dp(48));
            input.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
            input.setHorizontallyScrolling(false);
            input.setMaxLines(3);
            input.setImeOptions(EditorInfo.IME_ACTION_SEND | EditorInfo.IME_FLAG_NO_EXTRACT_UI
                    | EditorInfo.IME_FLAG_NO_FULLSCREEN);
            input.setOnEditorActionListener((view, action, event) -> {
                send();
                return true;
            });
            input.setOnTouchListener((view, event) -> {
                if (event.getActionMasked() == MotionEvent.ACTION_UP) {
                    write(true);
                }
                return false;
            });
            input.addTextChangedListener(new TextWatcher() {
                @Override
                public void beforeTextChanged(CharSequence before, int at, int count, int after) {}

                @Override
                public void onTextChanged(CharSequence now, int at, int before, int count) {}

                @Override
                public void afterTextChanged(Editable now) {
                    if (writing) {
                        nativeDo("waits");
                    }
                    face();
                }
            });
            row.setGravity(Gravity.BOTTOM);
            row.setPadding(dp(8), 0, dp(8), dp(8));
            row.addView(input, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1));
            LayoutParams last = new LayoutParams(dp(48), dp(48));
            last.setMarginStart(dp(8));
            row.addView(lead, last);
            row.setVisibility(GONE);
            return row;
        }

        private void talk() {
            nativeDo(talking ? "quiet" : "talk");
        }

        private void end() {
            nativeDo(done ? "close" : "stop");
        }

        private void lead() {
            if (input.length() > 0) {
                send();
            } else {
                write(false);
                nativeDo(listening ? "hush" : "listen");
            }
        }

        private void send() {
            String said = input.getText().toString().trim();
            if (!said.isEmpty()) {
                write(false);
                nativeTell(said);
            }
        }

        private void write(boolean on) {
            if (writing == on || !isAttachedToWindow()) {
                return;
            }
            writing = on;
            WindowManager.LayoutParams place = (WindowManager.LayoutParams) getLayoutParams();
            int flag = WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE;
            if (on) {
                nativeDo("hush");
                input.requestFocus();
                main.postDelayed(watch, KEYS_MS);
            } else {
                keys.hideSoftInputFromWindow(getWindowToken(), 0);
                input.clearFocus();
                input.setText("");
            }
            place.flags = on ? place.flags & ~flag : place.flags | flag;
            windows.updateViewLayout(this, place);
        }

        private void watch() {
            settle(false);
            if (writing) {
                main.postDelayed(watch, KEYS_MS);
            }
        }

        @Override
        public void onWindowFocusChanged(boolean has) {
            super.onWindowFocusChanged(has);
            if (has && writing) {
                input.post(() -> keys.showSoftInput(input, 0));
            }
        }

        @Override
        public boolean dispatchKeyEvent(KeyEvent event) {
            if (event.getKeyCode() != KeyEvent.KEYCODE_BACK) {
                return super.dispatchKeyEvent(event);
            }
            if (event.getAction() == KeyEvent.ACTION_UP) {
                nativeDo("quiet");
            }
            return true;
        }

        private void face() {
            boolean said = input.getText().toString().trim().length() > 0;
            boolean lit = said || listening;
            lead.setVisibility(said || mic ? VISIBLE : GONE);
            lead.setImageResource(said ? R.drawable.ic_panel_send : R.drawable.ic_panel_mic);
            lead.setImageTintList(ColorStateList.valueOf(lit ? INK : QUIET));
            lead.setBackground(pill(lit ? AMBER : RAISED, 24));
            lead.setContentDescription(said ? "Send" : listening ? "Stop listening" : "Talk instead");
        }

        private void hear(JSONObject hearing) throws JSONException {
            boolean was = talking;
            talking = hearing != null && hearing.getBoolean("open");
            listening = talking && hearing.getBoolean("mic");
            row.setVisibility(talking ? VISIBLE : GONE);
            talk.setVisibility(done ? GONE : VISIBLE);
            talk.setImageResource(talking ? R.drawable.ic_panel_small_close
                    : mic ? R.drawable.ic_panel_mic : R.drawable.ic_panel_keyboard);
            talk.setContentDescription(talking ? "Close without saying anything"
                    : mic ? "Say or type what to change" : "Type what to change");
            if (!talking) {
                write(false);
                return;
            }
            String said = hearing.getString("words");
            String hint = !listening ? "Type what to change"
                    : said.isEmpty() ? "Say or type what to change" : said;
            if (!hint.contentEquals(input.getHint() == null ? "" : input.getHint())) {
                input.setHint(hint);
                input.requestLayout();
            }
            face();
            if (!was) {
                row.setAlpha(0);
                row.animate().alpha(1).setDuration(180).setInterpolator(IN);
                if (!mic) {
                    write(true);
                }
            }
        }

        @Override
        public boolean onInterceptTouchEvent(MotionEvent event) {
            return pull(event);
        }

        @Override
        public boolean onTouchEvent(MotionEvent event) {
            pull(event);
            return true;
        }

        @Override
        protected void onConfigurationChanged(Configuration now) {
            super.onConfigurationChanged(now);
            main.post(() -> {
                if (isAttachedToWindow()) {
                    ((WindowManager.LayoutParams) getLayoutParams()).width = wide();
                    settle(true);
                }
            });
        }

        private boolean pull(MotionEvent event) {
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    WindowManager.LayoutParams place = (WindowManager.LayoutParams) getLayoutParams();
                    downX = event.getRawX();
                    downY = event.getRawY();
                    fromX = place.x;
                    fromY = place.y;
                    held = false;
                    return false;
                case MotionEvent.ACTION_MOVE:
                    float byX = event.getRawX() - downX;
                    float byY = event.getRawY() - downY;
                    if (!held && Math.hypot(byX, byY) > slop) {
                        held = true;
                        halt();
                    }
                    if (held) {
                        float[] free = free();
                        float right = (free[0] + free[2]) * density - getWidth();
                        float low = (free[1] + free[3]) * density - getHeight();
                        move(this, dp(within(fromX + byX, free[0] * density, right) / density),
                                dp(within(fromY + byY, free[1] * density, low) / density));
                    }
                    return held;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    boolean was = held;
                    held = false;
                    if (was) {
                        WindowManager.LayoutParams at = (WindowManager.LayoutParams) getLayoutParams();
                        nativeMoved(free(), getWidth() / density, getHeight() / density,
                                at.x / density, at.y / density);
                        settle(false);
                    }
                    return was;
                default:
                    return held;
            }
        }

        private float within(float at, float least, float most) {
            return Math.max(least, Math.min(most, at));
        }

        private TextView small(String name, int ground, int ink, Runnable act) {
            TextView made = key(name, ground, ink, 10);
            made.setBackground(new InsetDrawable(made.getBackground(), 0, dp(7), 0, dp(7)));
            made.setPadding(dp(14), 0, dp(14), 0);
            made.setOnClickListener(pressed -> act.run());
            return made;
        }

        void show(JSONObject shown) throws JSONException {
            String mode = shown.getString("mode");
            done = mode.equals("done");
            boolean strong = done || mode.equals("lost");
            title.setText(shown.getString("title"));
            title.setTypeface(strong ? MEDIUM : Typeface.DEFAULT);
            sub.setText(shown.getString("sub"));
            sub.setVisibility(sub.length() == 0 ? GONE : VISIBLE);
            on.setVisibility(mode.equals("yours") ? VISIBLE : GONE);
            boolean back = done && shown.getBoolean("undo");
            undo.setVisibility(back ? VISIBLE : GONE);
            open.setVisibility(done && !back ? VISIBLE : GONE);
            both.setClickable(back);
            end.setImageResource(done ? R.drawable.ic_panel_small_close : R.drawable.ic_panel_stop);
            end.setImageTintList(ColorStateList.valueOf(done ? QUIET : AMBER));
            end.setContentDescription(done ? "Close" : "Stop");
            mark.away(shown.getBoolean("away"));
            mic = shown.getBoolean("mic");
            hear(shown.optJSONObject("hearing"));
        }
    }

    private static Paint stroke(int color, float wide) {
        Paint made = new Paint(Paint.ANTI_ALIAS_FLAG);
        made.setStyle(Paint.Style.STROKE);
        made.setStrokeCap(Paint.Cap.ROUND);
        made.setStrokeJoin(Paint.Join.ROUND);
        made.setColor(color);
        made.setStrokeWidth(wide);
        return made;
    }

    private static Path inner() {
        Path made = new Path();
        made.moveTo(7.3f, 11.61f);
        made.lineTo(7.3f, 8.4f);
        made.quadTo(7.3f, 7.3f, 8.4f, 7.3f);
        made.lineTo(11.61f, 7.3f);
        return made;
    }

    private static Path half(boolean closed) {
        Path made = new Path();
        made.moveTo(3.7f, 15.21f);
        made.lineTo(3.7f, 5.4f);
        made.quadTo(3.7f, 3.7f, 5.4f, 3.7f);
        made.lineTo(18.8f, 3.7f);
        made.quadTo(20.3f, 3.7f, 19.35f, 4.65f);
        if (closed) {
            made.lineTo(4.65f, 19.35f);
            made.quadTo(3.7f, 20.3f, 3.7f, 18.8f);
            made.close();
        } else {
            made.lineTo(12, 12);
        }
        return made;
    }

    private final class Mark extends View {
        private final Paint line = stroke(AMBER, 1.9f);
        private final Path upper = half(false);
        private final Path lower = new Path();
        private boolean away;

        Mark() {
            super(service);
            upper.addPath(inner());
            lower.moveTo(12, 12);
            lower.lineTo(4.65f, 19.35f);
            lower.quadTo(3.7f, 20.3f, 5.2f, 20.3f);
            lower.lineTo(18.6f, 20.3f);
            lower.quadTo(20.3f, 20.3f, 20.3f, 18.6f);
            lower.lineTo(20.3f, 8.79f);
            lower.moveTo(16.7f, 12.39f);
            lower.lineTo(16.7f, 15.6f);
            lower.quadTo(16.7f, 16.7f, 15.6f, 16.7f);
            lower.lineTo(12.39f, 16.7f);
        }

        void away(boolean now) {
            if (away != now) {
                away = now;
                invalidate();
            }
        }

        @Override
        protected void onDraw(Canvas canvas) {
            canvas.scale(getWidth() / 24f, getHeight() / 24f);
            line.setAlpha(255);
            canvas.drawPath(lower, line);
            line.setAlpha(away ? 41 : 255);
            canvas.drawPath(upper, line);
        }
    }

    private final class Sky extends View {
        private final Paint amber = stroke(AMBER, 3);
        private final Paint ink = stroke(INK, 1.5f);
        private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final TextPaint words = new TextPaint(Paint.ANTI_ALIAS_FLAG);
        private final Path body = half(true);
        private final Path mark = inner();
        private final Path tick = new Path();
        private final Path corners = new Path();
        private final int[] spot = new int[2];
        private String said = "";
        private RectF beside = new RectF();

        Sky() {
            super(service);
            setBackgroundColor(Color.TRANSPARENT);
            tick.moveTo(6.6f, 9.2f);
            tick.lineTo(8.6f, 11.2f);
            tick.lineTo(12.4f, 6.9f);
            words.setColor(PAPER);
            words.setTypeface(MEDIUM);
            words.setTextSize(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 15,
                    service.getResources().getDisplayMetrics()));
        }

        void show(JSONObject note) throws JSONException {
            said = note == null ? "" : note.getString("text");
            if (note != null) {
                JSONArray place = note.getJSONArray("beside");
                float left = (float) place.getDouble(0) * density;
                float top = (float) place.getDouble(1) * density;
                beside = new RectF(left, top, left + (float) place.getDouble(2) * density,
                        top + (float) place.getDouble(3) * density);
            }
            invalidate();
        }

        @Override
        protected void onDraw(Canvas canvas) {
            if (bar == null) {
                return;
            }
            bar.mark.getLocationOnScreen(spot);
            float[] now = nativePicture(spot[0] / density + CORNER, spot[1] / density + CORNER);
            canvas.save();
            canvas.scale(density, density);
            paint(canvas, now);
            canvas.restore();
            if (!said.isEmpty()) {
                label(canvas);
            }
            if (now[0] > 0) {
                postInvalidateOnAnimation();
            }
        }

        private void paint(Canvas canvas, float[] now) {
            int at = 1;
            for (int left = (int) now[at++]; left > 0; left--, at += 6) {
                amber.setStrokeWidth(now[at + 4]);
                amber.setAlpha(Math.round(now[at + 5] * 255));
                canvas.drawLine(now[at], now[at + 1], now[at + 2], now[at + 3], amber);
            }
            for (int left = (int) now[at++]; left > 0; left--, at += 5) {
                round(now[at], now[at + 1], now[at + 2], now[at + 3]);
                int alpha = Math.round(now[at + 4] * 255);
                ink.setStrokeWidth(5.5f);
                ink.setAlpha(alpha);
                canvas.drawPath(corners, ink);
                amber.setStrokeWidth(3);
                amber.setAlpha(alpha);
                canvas.drawPath(corners, amber);
            }
            if (now[at + 3] > 0) {
                amber.setStrokeWidth(3);
                amber.setAlpha(Math.round(now[at + 3] * 255));
                canvas.drawCircle(now[at], now[at + 1], now[at + 2], amber);
            }
            at += 4;
            int alpha = Math.round(now[at + 3] * 255);
            if (alpha == 0) {
                return;
            }
            canvas.translate(now[at], now[at + 1]);
            canvas.scale(now[at + 2], now[at + 2]);
            canvas.translate(-CORNER, -CORNER);
            fill.setColor(now[at + 4] == 1 ? Color.WHITE : AMBER);
            fill.setAlpha(alpha);
            canvas.drawPath(body, fill);
            ink.setAlpha(alpha);
            ink.setStrokeWidth(1.5f);
            canvas.drawPath(body, ink);
            ink.setStrokeWidth(1.9f);
            canvas.drawPath(now[at + 4] == 2 ? tick : mark, ink);
        }

        private void round(float x, float y, float wide, float high) {
            float bend = Math.min(6, Math.min(wide, high) / 4);
            float far = Math.min(16, Math.min(wide * 0.42f, high * 0.46f));
            float right = x + wide;
            float low = y + high;
            corners.rewind();
            corners.moveTo(x, y + far);
            corners.lineTo(x, y + bend);
            corners.quadTo(x, y, x + bend, y);
            corners.lineTo(x + far, y);
            corners.moveTo(right, low - far);
            corners.lineTo(right, low - bend);
            corners.quadTo(right, low, right - bend, low);
            corners.lineTo(right - far, low);
        }

        private void label(Canvas canvas) {
            int side = dp(EDGE);
            int gap = dp(26);
            int most = Math.min(dp(BAR), getWidth() - side * 2) - side * 2;
            int wide = Math.max(1, Math.min(most, (int) Math.ceil(words.measureText(said))));
            StaticLayout text = StaticLayout.Builder.obtain(said, 0, said.length(), words, wide).build();
            float width = wide + side * 2;
            float height = text.getHeight() + dp(20);
            float left = Math.max(side, Math.min(getWidth() - side - width, beside.centerX() - width / 2));
            float below = beside.bottom + gap;
            float top = below + height < getHeight() - dp(48) ? below : beside.top - gap - height;
            RectF ground = new RectF(left, top, left + width, top + height);
            fill.setColor(NIGHT);
            canvas.drawRoundRect(ground, dp(12), dp(12), fill);
            canvas.save();
            canvas.translate(left + side, top + dp(10));
            text.draw(canvas);
            canvas.restore();
        }
    }
}
