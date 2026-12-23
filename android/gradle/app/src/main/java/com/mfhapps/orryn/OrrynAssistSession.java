package com.mfhapps.orryn;

import android.app.KeyguardManager;
import android.app.assist.AssistStructure;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.Region;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.net.Uri;
import android.os.Bundle;
import android.service.voice.VoiceInteractionSession;
import android.text.InputType;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.animation.PathInterpolator;
import android.view.inputmethod.EditorInfo;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONObject;

final class OrrynAssistSession extends VoiceInteractionSession {
    static final int WANTS = SHOW_WITH_ASSIST;
    private static final int MOST_SEEN = 12_000;
    private static final int MARGIN = 12;
    private static final PathInterpolator IN = new PathInterpolator(0.16f, 1f, 0.3f, 1f);
    private static final PathInterpolator OUT = new PathInterpolator(0.7f, 0f, 0.84f, 0f);

    private final Context context;
    private int surface;
    private int raised;
    private int line;
    private int text;
    private int quiet;
    private int accent;
    private int onAccent;

    private FrameLayout root;
    private LinearLayout card;
    private TextView title;
    private Wave wave;
    private ImageView keyboard;
    private ImageView main;
    private TextView said;
    private TextView doing;
    private TextView answer;
    private ScrollView answerRoom;
    private TextView problem;
    private LinearLayout ask;
    private TextView askTitle;
    private TextView askText;
    private TextView askNote;
    private TextView accept;
    private LinearLayout field;
    private EditText input;
    private LinearLayout foot;
    private TextView screen;
    private TextView insert;
    private TextView copy;
    private long asking;
    private boolean typing;
    private boolean leaving;
    private boolean locked;
    private AudioFocusRequest focus;

    OrrynAssistSession(Context context) {
        super(context);
        this.context = context;
    }

    private int dp(float size) {
        return Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, size,
                context.getResources().getDisplayMetrics()));
    }

    private void paint() {
        boolean dark = (context.getResources().getConfiguration().uiMode
                & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        surface = dark ? 0xFF161617 : 0xFFFFFFFF;
        raised = dark ? 0xFF232325 : 0xFFF1F0EE;
        line = dark ? 0x1FFFFFFF : 0x1F000000;
        text = dark ? 0xFFF4F3F1 : 0xFF17171A;
        quiet = dark ? 0xFFA3A2A6 : 0xFF66656B;
        accent = dark ? 0xFFE5A446 : 0xFF8A5A10;
        onAccent = dark ? 0xFF17120A : 0xFFFFFFFF;
    }

    private GradientDrawable shape(int color, float radius) {
        GradientDrawable made = new GradientDrawable();
        made.setColor(color);
        made.setCornerRadius(dp(radius));
        return made;
    }

    private TextView words(float size, int color) {
        TextView made = new TextView(context);
        made.setTextSize(TypedValue.COMPLEX_UNIT_SP, size);
        made.setTextColor(color);
        made.setLineSpacing(0, 1.18f);
        return made;
    }

    private ImageView icon(int picture, String name, Runnable act) {
        ImageView made = new ImageView(context);
        made.setImageResource(picture);
        made.setImageTintList(ColorStateList.valueOf(quiet));
        made.setScaleType(ImageView.ScaleType.CENTER_INSIDE);
        made.setPadding(dp(12), dp(12), dp(12), dp(12));
        made.setBackground(new RippleDrawable(ColorStateList.valueOf(line), null, shape(0xFFFFFFFF, 24)));
        made.setContentDescription(name);
        made.setOnClickListener(view -> {
            view.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK);
            act.run();
        });
        return made;
    }

    private TextView chip(String name, int back, int front, Runnable act) {
        TextView made = words(14, front);
        made.setText(name);
        made.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        made.setGravity(Gravity.CENTER);
        made.setMinHeight(dp(44));
        made.setPadding(dp(16), 0, dp(16), 0);
        made.setBackground(new RippleDrawable(ColorStateList.valueOf(line), shape(back, 22), null));
        made.setOnClickListener(view -> {
            view.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK);
            act.run();
        });
        return made;
    }

    private LinearLayout.LayoutParams under(int gap) {
        LinearLayout.LayoutParams made = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        made.topMargin = dp(gap);
        return made;
    }

    private LinearLayout.LayoutParams side(int width, int height, int gap) {
        LinearLayout.LayoutParams made = new LinearLayout.LayoutParams(
                width > 0 ? dp(width) : width, height > 0 ? dp(height) : height);
        made.setMarginStart(dp(gap));
        return made;
    }

    @Override
    public View onCreateContentView() {
        paint();
        root = new FrameLayout(context);
        card = new LinearLayout(context);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setPadding(dp(20), dp(12), dp(12), dp(16));
        GradientDrawable back = shape(surface, 28);
        back.setStroke(dp(1), line);
        card.setBackground(back);
        card.setElevation(dp(12));

        card.addView(header());
        said = words(15, quiet);
        said.setPadding(0, 0, dp(8), 0);
        card.addView(said, under(8));
        doing = words(14, accent);
        card.addView(doing, under(8));

        answer = words(17, text);
        answer.setTextIsSelectable(true);
        answer.setDefaultFocusHighlightEnabled(false);
        answer.setPadding(0, 0, dp(8), 0);
        answerRoom = new ScrollView(context) {
            @Override
            protected void onMeasure(int width, int height) {
                int most = context.getResources().getDisplayMetrics().heightPixels * 2 / 5;
                super.onMeasure(width, View.MeasureSpec.makeMeasureSpec(most, View.MeasureSpec.AT_MOST));
            }
        };
        answerRoom.setVerticalFadingEdgeEnabled(true);
        answerRoom.setDefaultFocusHighlightEnabled(false);
        answerRoom.addView(answer);
        card.addView(answerRoom, under(10));

        problem = words(15, text);
        problem.setPadding(0, 0, dp(8), 0);
        card.addView(problem, under(10));
        card.addView(approval(), under(12));
        LinearLayout.LayoutParams writing = under(12);
        writing.setMarginEnd(dp(8));
        card.addView(typed(), writing);
        card.addView(footer(), under(12));

        FrameLayout.LayoutParams place = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM);
        int wide = context.getResources().getDisplayMetrics().widthPixels;
        if (wide > dp(600)) {
            place.width = dp(560);
            place.gravity = Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL;
        }
        place.setMargins(dp(MARGIN), dp(MARGIN), dp(MARGIN), dp(MARGIN));
        root.addView(card, place);
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            android.graphics.Insets edges = insets.getInsets(
                    WindowInsets.Type.systemBars() | WindowInsets.Type.ime() | WindowInsets.Type.displayCutout());
            view.setPadding(edges.left, edges.top, edges.right, edges.bottom);
            return insets;
        });
        render(OrrynAssist.look);
        return root;
    }

    private View header() {
        LinearLayout row = new LinearLayout(context);
        row.setGravity(Gravity.CENTER_VERTICAL);
        ImageView mark = new ImageView(context);
        mark.setImageResource(R.drawable.ic_stat_orryn);
        mark.setImageTintList(ColorStateList.valueOf(accent));
        row.addView(mark, new LinearLayout.LayoutParams(dp(26), dp(26)));
        title = words(17, text);
        title.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        title.setSingleLine(true);
        title.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        LinearLayout.LayoutParams grow = new LinearLayout.LayoutParams(0,
                ViewGroup.LayoutParams.WRAP_CONTENT, 1);
        grow.setMarginStart(dp(12));
        row.addView(title, grow);
        wave = new Wave(context);
        row.addView(wave, side(56, 28, 8));
        keyboard = icon(R.drawable.ic_panel_keyboard, "Type instead", () -> type(!typing));
        row.addView(keyboard, side(48, 48, 4));
        main = icon(R.drawable.ic_panel_mic, "Talk", () -> OrrynAssist.nativeDo("press"));
        main.setBackground(new RippleDrawable(ColorStateList.valueOf(line), shape(accent, 24), null));
        main.setImageTintList(ColorStateList.valueOf(onAccent));
        row.addView(main, side(48, 48, 0));
        row.addView(icon(R.drawable.ic_panel_close, "Close", this::shut), side(48, 48, 0));
        return row;
    }

    private View approval() {
        ask = new LinearLayout(context);
        ask.setOrientation(LinearLayout.VERTICAL);
        ask.setPadding(dp(16), dp(14), dp(16), dp(14));
        ask.setBackground(shape(raised, 18));
        askTitle = words(15, text);
        askTitle.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        askText = words(15, text);
        askNote = words(13, quiet);
        ask.addView(askTitle);
        ask.addView(askText, under(4));
        ask.addView(askNote, under(4));
        LinearLayout row = new LinearLayout(context);
        accept = chip("Allow", accent, onAccent, () -> {
            if (locked) {
                OrrynAssist.nativeDo("app");
            } else {
                OrrynAssist.nativeAnswer(asking, true);
            }
        });
        row.addView(accept);
        row.addView(chip("Skip", 0, quiet, () -> OrrynAssist.nativeAnswer(asking, false)),
                side(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, 8));
        ask.addView(row, under(12));
        return ask;
    }

    private View typed() {
        field = new LinearLayout(context);
        field.setGravity(Gravity.CENTER_VERTICAL);
        field.setPadding(dp(16), dp(2), dp(4), dp(2));
        field.setBackground(shape(raised, 26));
        input = new EditText(context);
        input.setBackground(null);
        input.setHint("Ask Orryn");
        input.setTextColor(text);
        input.setHintTextColor(quiet);
        input.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        input.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
        input.setImeOptions(EditorInfo.IME_ACTION_SEND | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        input.setOnEditorActionListener((view, action, event) -> {
            send();
            return true;
        });
        field.addView(input, new LinearLayout.LayoutParams(0, dp(48), 1));
        ImageView go = icon(R.drawable.ic_panel_send, "Send", this::send);
        go.setImageTintList(ColorStateList.valueOf(accent));
        field.addView(go, side(48, 48, 4));
        return field;
    }

    private View footer() {
        foot = new LinearLayout(context);
        screen = chip("This screen", raised, text, () -> OrrynAssist.nativeDo("see"));
        insert = chip("Insert", accent, onAccent, () -> OrrynAssist.nativeDo("insert"));
        copy = chip("Copy", 0, quiet, () -> {
            context.getSystemService(ClipboardManager.class)
                    .setPrimaryClip(ClipData.newPlainText("Orryn", answer.getText()));
            copy.setText("Copied");
        });
        int fit = ViewGroup.LayoutParams.WRAP_CONTENT;
        foot.addView(insert);
        foot.addView(screen);
        foot.addView(copy, side(fit, fit, 4));
        View gap = new View(context);
        foot.addView(gap, new LinearLayout.LayoutParams(0, 1, 1));
        foot.addView(chip("Open Orryn", 0, accent, () -> OrrynAssist.nativeDo("app")));
        return foot;
    }

    private void send() {
        String said = input.getText().toString().trim();
        if (!said.isEmpty()) {
            input.setText("");
            type(false);
            OrrynAssist.nativeType(said);
        }
    }

    private void type(boolean on) {
        typing = on;
        field.setVisibility(on ? View.VISIBLE : View.GONE);
        focusable(true);
        if (on) {
            OrrynAssist.nativeDo("typing");
            input.requestFocus();
        } else {
            OrrynAssist.nativeDo("typed");
            input.clearFocus();
        }
        input.post(() -> {
            if (input.getWindowInsetsController() == null) {
                return;
            }
            if (on) {
                input.getWindowInsetsController().show(WindowInsets.Type.ime());
            } else {
                input.getWindowInsetsController().hide(WindowInsets.Type.ime());
            }
        });
    }

    private void focusable(boolean on) {
        Window window = getWindow() == null ? null : getWindow().getWindow();
        if (window == null) {
            return;
        }
        if (on) {
            window.clearFlags(WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE);
        } else {
            window.addFlags(WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE);
        }
    }

    private static void put(TextView view, String words) {
        view.setVisibility(words.isEmpty() ? View.GONE : View.VISIBLE);
        if (!words.contentEquals(view.getText())) {
            view.setText(words);
        }
    }

    void render(JSONObject now) {
        if (card == null || now == null || leaving) {
            return;
        }
        String stage = now.optString("stage", "idle");
        String pair = now.optString("pair");
        title.setText(pair.isEmpty() || !stage.equals("listening") ? now.optString("title", "Ready") : pair);
        wave.moves(stage.equals("listening") || stage.equals("speaking"));
        boolean listening = stage.equals("listening");
        boolean idle = stage.equals("idle");
        main.setImageResource(idle ? R.drawable.ic_panel_mic
                : listening ? R.drawable.ic_panel_check : R.drawable.ic_panel_stop);
        main.setContentDescription(idle ? "Talk" : listening ? "Done talking" : "Stop");
        main.setVisibility(now.optBoolean("ready") ? View.VISIBLE : View.GONE);
        put(said, now.optString("said"));
        put(doing, now.optString("doing"));
        String before = answer.getText().toString();
        String words = now.optString("answer");
        put(answer, words);
        answerRoom.setVisibility(words.isEmpty() ? View.GONE : View.VISIBLE);
        if (!words.equals(before)) {
            copy.setText("Copy");
            answerRoom.post(() -> answerRoom.fullScroll(View.FOCUS_DOWN));
        }
        put(problem, now.optString("problem"));

        JSONObject question = now.optJSONObject("ask");
        ask.setVisibility(question == null ? View.GONE : View.VISIBLE);
        if (question != null) {
            asking = question.optLong("id");
            put(askTitle, question.optString("title"));
            put(askText, question.optString("text"));
            put(askNote, question.optString("note"));
            accept.setText(locked ? "Unlock to decide" : question.optString("accept", "Allow"));
        }
        boolean working = now.optBoolean("busy");
        boolean shown = !words.isEmpty() && !working;
        insert.setVisibility(shown && now.optBoolean("fills") ? View.VISIBLE : View.GONE);
        copy.setVisibility(shown ? View.VISIBLE : View.GONE);
        screen.setVisibility(!locked && !working && !now.optBoolean("fills") && words.isEmpty()
                ? View.VISIBLE : View.GONE);
        foot.setVisibility(question == null ? View.VISIBLE : View.GONE);
        if (now.optBoolean("typing") && !typing && !now.optBoolean("ready")) {
            type(true);
        }
        focusable(typing || !working);
        setKeepAwake(!idle);
    }

    @Override
    public void onCreate() {
        super.onCreate();
        Window window = getWindow().getWindow();
        if (window != null) {
            window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        }
    }

    @Override
    public void onShow(Bundle args, int flags) {
        super.onShow(args, flags);
        OrrynAssist.session = this;
        leaving = false;
        typing = false;
        locked = context.getSystemService(KeyguardManager.class).isKeyguardLocked();
        if (args == null || !args.getBoolean(OrrynAssist.AGAIN)) {
            OrrynAssist.seen = null;
            OrrynAssist.look = new JSONObject();
            OrrynAssist.nativeOpen(locked);
        }
        setContentView(onCreateContentView());
        field.setVisibility(View.GONE);
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
                .setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_ASSISTANT)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                .build();
        context.getSystemService(AudioManager.class).requestAudioFocus(focus);
        card.setAlpha(0);
        card.setTranslationY(dp(48));
        card.animate().alpha(1).translationY(0).setDuration(280).setInterpolator(IN).start();
    }

    private void shut() {
        OrrynAssist.nativeDo("close");
        dismiss();
    }

    void dismiss() {
        if (leaving || card == null) {
            return;
        }
        leaving = true;
        card.animate().alpha(0).translationY(dp(32)).setDuration(160).setInterpolator(OUT)
                .withEndAction(this::hide).start();
    }

    @Override
    public void onBackPressed() {
        if (typing) {
            type(false);
        } else {
            shut();
        }
    }

    @Override
    public void onHide() {
        if (!leaving) {
            OrrynAssist.nativeDo("leave");
        }
        if (OrrynAssist.session == this) {
            OrrynAssist.session = null;
        }
        OrrynAssist.seen = null;
        if (focus != null) {
            context.getSystemService(AudioManager.class).abandonAudioFocusRequest(focus);
            focus = null;
        }
        super.onHide();
    }

    @Override
    public void onComputeInsets(Insets insets) {
        super.onComputeInsets(insets);
        if (card == null || card.getHeight() == 0) {
            return;
        }
        Rect place = new Rect();
        card.getGlobalVisibleRect(place);
        insets.touchableInsets = Insets.TOUCHABLE_INSETS_REGION;
        insets.touchableRegion.set(new Region(place));
    }

    @Override
    public void onHandleAssist(AssistState state) {
        AssistStructure shown = state.getAssistStructure();
        if (shown == null || shown.getActivityComponent() == null) {
            return;
        }
        StringBuilder found = new StringBuilder();
        Uri page = state.getAssistContent() == null ? null : state.getAssistContent().getWebUri();
        if (page != null) {
            found.append(page).append('\n');
        }
        for (int at = 0; at < shown.getWindowNodeCount(); at++) {
            gather(shown.getWindowNodeAt(at).getRootViewNode(), found, 0);
        }
        String app = shown.getActivityComponent().getPackageName();
        if (found.length() > 0) {
            OrrynAssist.seen = new JSONArray().put(app).put(OrrynBridge.appLabel(app)).put(found.toString());
        }
    }

    private static void gather(AssistStructure.ViewNode node, StringBuilder into, int depth) {
        if (node == null || depth > 60 || into.length() > MOST_SEEN
                || node.getVisibility() != View.VISIBLE || node.isAssistBlocked()) {
            return;
        }
        int kind = node.getInputType();
        int variation = kind & (InputType.TYPE_MASK_CLASS | InputType.TYPE_MASK_VARIATION);
        boolean secret = variation == (InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD)
                || variation == (InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD)
                || variation == (InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD)
                || variation == (InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_VARIATION_PASSWORD);
        CharSequence words = node.getText() == null || node.getText().length() == 0
                ? node.getContentDescription() : node.getText();
        if (!secret && words != null && words.toString().trim().length() > 0) {
            into.append(words.toString().trim()).append('\n');
        }
        for (int at = 0; at < node.getChildCount(); at++) {
            gather(node.getChildAt(at), into, depth + 1);
        }
    }

    private final class Wave extends View {
        private static final int BARS = 9;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final float[] levels = new float[12];
        private boolean moving;

        Wave(Context context) {
            super(context);
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        }

        void moves(boolean on) {
            moving = on;
            if (!on) {
                java.util.Arrays.fill(levels, 0);
            }
            invalidate();
        }

        @Override
        protected void onDraw(Canvas canvas) {
            if (moving) {
                OrrynAssist.nativeLevels(levels);
            }
            paint.setColor(moving ? accent : quiet);
            float step = getWidth() / (float) BARS;
            float thick = step * 0.42f;
            float middle = getHeight() / 2f;
            for (int at = 0; at < BARS; at++) {
                int from = Math.abs(at - BARS / 2) * 2;
                float tall = Math.max(thick, getHeight() * (0.14f + 0.86f * Math.min(1, levels[from])));
                float left = step * at + (step - thick) / 2;
                canvas.drawRoundRect(left, middle - tall / 2, left + thick, middle + tall / 2,
                        thick / 2, thick / 2, paint);
            }
            if (moving) {
                postInvalidateOnAnimation();
            }
        }
    }
}
