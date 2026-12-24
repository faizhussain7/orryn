package com.mfhapps.orryn;

import android.app.KeyguardManager;
import android.app.assist.AssistStructure;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.Region;
import android.graphics.Typeface;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.net.Uri;
import android.os.Bundle;
import android.service.voice.VoiceInteractionSession;
import android.text.Editable;
import android.text.InputType;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.transition.AutoTransition;
import android.transition.TransitionManager;
import android.transition.TransitionSet;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.animation.PathInterpolator;
import android.view.inputmethod.EditorInfo;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.concurrent.CountDownLatch;

final class OrrynAssistSession extends VoiceInteractionSession {
    static final int WANTS = SHOW_WITH_ASSIST;
    private static final int MOST_SEEN = 12_000;
    private static final int MARGIN = 8;
    private static final String LOOK = "look";
    private static final String PLACE = "orryn-panel";
    private static final int PULL_AWAY = 96;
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
    private TextView hint;
    private View halo;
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
    private LinearLayout offer;
    private TextView offered;
    private TextView take;
    private EditText input;
    private View chips;
    private TextView pair;
    private TextView screen;
    private TextView insert;
    private TextView copy;
    private ImageView speaker;
    private View ideasRoom;
    private LinearLayout ideas;
    private String offeredIdeas = "";
    private float restX;
    private float restY;
    private float fromX;
    private float fromY;
    private float downX;
    private float downY;
    private long asking;
    private String stage = "idle";
    private String arrangement = "";
    private boolean ready;
    private boolean typing;
    private boolean leaving;
    private boolean locked;
    private CountDownLatch looking;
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

    private LinearLayout.LayoutParams inside(int gap) {
        LinearLayout.LayoutParams made = under(gap);
        made.setMarginStart(dp(12));
        made.setMarginEnd(dp(12));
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
        card.setPadding(dp(8), dp(8), dp(8), dp(8));
        GradientDrawable back = shape(surface, 36);
        back.setStroke(dp(1), line);
        card.setBackground(back);
        card.setElevation(dp(12));

        View handle = new View(context);
        handle.setBackground(shape(line, 2));
        LinearLayout.LayoutParams grab = new LinearLayout.LayoutParams(dp(36), dp(4));
        grab.gravity = Gravity.CENTER_HORIZONTAL;
        card.addView(handle, grab);
        View top = header();
        top.setOnTouchListener(this::drag);
        card.addView(top);
        card.setOnTouchListener(this::drag);
        SharedPreferences place = context.getSharedPreferences(PLACE, Context.MODE_PRIVATE);
        restX = place.getFloat("x", 0);
        restY = place.getFloat("y", 0);
        said = words(20, text);
        said.setEllipsize(TextUtils.TruncateAt.END);
        card.addView(said, inside(4));
        doing = words(15, accent);
        card.addView(doing, inside(8));

        answer = words(17, text);
        answer.setTextIsSelectable(true);
        answer.setDefaultFocusHighlightEnabled(false);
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
        card.addView(answerRoom, inside(8));

        problem = words(15, text);
        card.addView(problem, inside(8));
        card.addView(offering(), inside(12));
        card.addView(approval(), under(12));
        card.addView(suggestions(), under(12));
        card.addView(actions(), under(12));
        card.addView(dock(), under(8));

        FrameLayout.LayoutParams spot = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM);
        int wide = context.getResources().getDisplayMetrics().widthPixels;
        if (wide > dp(600)) {
            spot.width = dp(560);
            spot.gravity = Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL;
        }
        spot.setMargins(dp(MARGIN), dp(MARGIN), dp(MARGIN), dp(MARGIN));
        root.addView(card, spot);
        card.addOnLayoutChangeListener((view, l, t, r, b, wasL, wasT, wasR, wasB) -> {
            if (!leaving && (t != wasT || b != wasB || l != wasL)) {
                settle();
            }
        });
        root.getViewTreeObserver().addOnWindowFocusChangeListener(has -> {
            if (has && typing) {
                keys(true);
            }
        });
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
        LinearLayout.LayoutParams first = new LinearLayout.LayoutParams(dp(24), dp(24));
        first.setMarginStart(dp(12));
        row.addView(mark, first);
        title = words(15, quiet);
        title.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        title.setSingleLine(true);
        title.setEllipsize(TextUtils.TruncateAt.END);
        title.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        LinearLayout.LayoutParams grow = new LinearLayout.LayoutParams(0,
                ViewGroup.LayoutParams.WRAP_CONTENT, 1);
        grow.setMarginStart(dp(10));
        row.addView(title, grow);
        speaker = icon(R.drawable.ic_panel_sound, "Speak answers", () -> OrrynAssist.nativeDo("speaker"));
        row.addView(speaker, side(48, 48, 4));
        row.addView(icon(R.drawable.ic_panel_open, "Open in Orryn", () -> OrrynAssist.nativeDo("app")),
                side(48, 48, 0));
        row.addView(icon(R.drawable.ic_panel_close, "Close", this::shut), side(48, 48, 0));
        return row;
    }

    private float keptX(float x) {
        float room = Math.max(0, (root.getWidth() - card.getWidth()) / 2f - dp(MARGIN));
        return Math.max(-room, Math.min(room, x));
    }

    private float keptY(float y) {
        float room = Math.max(0, card.getTop() - root.getPaddingTop() - dp(MARGIN));
        return Math.max(-room, Math.min(0, y));
    }

    private void settle() {
        card.setTranslationX(keptX(restX));
        card.setTranslationY(keptY(restY));
    }

    private boolean drag(View view, MotionEvent event) {
        float x = event.getRawX() - downX;
        float y = event.getRawY() - downY;
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                card.animate().cancel();
                card.setAlpha(1);
                downX = event.getRawX();
                downY = event.getRawY();
                fromX = card.getTranslationX();
                fromY = card.getTranslationY();
                return true;
            case MotionEvent.ACTION_MOVE:
                float pulled = fromY + y;
                card.setTranslationX(keptX(fromX + x));
                card.setTranslationY(pulled > 0 ? pulled : keptY(pulled));
                return true;
            case MotionEvent.ACTION_UP:
                if (fromY + y > dp(PULL_AWAY)) {
                    shut();
                    return true;
                }
                restX = keptX(fromX + x);
                restY = keptY(fromY + y);
                context.getSharedPreferences(PLACE, Context.MODE_PRIVATE).edit()
                        .putFloat("x", restX).putFloat("y", restY).apply();
                card.animate().translationX(restX).translationY(restY).setDuration(180)
                        .setInterpolator(IN).withEndAction(card::requestLayout).start();
                return true;
            case MotionEvent.ACTION_CANCEL:
                settle();
                return true;
            default:
                return false;
        }
    }

    private View suggestions() {
        ideas = new LinearLayout(context);
        HorizontalScrollView room = new HorizontalScrollView(context);
        room.setHorizontalScrollBarEnabled(false);
        room.setPadding(dp(4), 0, 0, 0);
        room.setClipToPadding(false);
        room.addView(ideas);
        ideasRoom = room;
        return room;
    }

    private void suggest(JSONArray list) {
        String now = list == null ? "" : list.toString();
        if (!now.equals(offeredIdeas)) {
            offeredIdeas = now;
            ideas.removeAllViews();
            for (int at = 0; list != null && at < list.length(); at++) {
                String idea = list.optString(at);
                LinearLayout.LayoutParams next = side(ViewGroup.LayoutParams.WRAP_CONTENT,
                        ViewGroup.LayoutParams.WRAP_CONTENT, 0);
                next.setMarginEnd(dp(8));
                ideas.addView(chip(idea, raised, text, () -> OrrynAssist.nativeType(idea)), next);
            }
        }
        ideasRoom.setVisibility(ideas.getChildCount() == 0 || typing || locked ? View.GONE : View.VISIBLE);
    }

    private static String steps(JSONObject now) {
        JSONArray list = now.optJSONArray("steps");
        StringBuilder made = new StringBuilder();
        for (int at = 0; list != null && at < list.length(); at++) {
            JSONObject step = list.optJSONObject(at);
            made.append(made.length() == 0 ? "" : "\n")
                    .append(step.optBoolean("failed") ? "\u2715  " : step.optBoolean("done") ? "\u2713  " : "\u2022  ")
                    .append(step.optString("label"));
        }
        return made.length() == 0 ? now.optString("doing") : made.toString();
    }

    private View offering() {
        offer = new LinearLayout(context);
        offer.setGravity(Gravity.CENTER_VERTICAL);
        offered = words(14, quiet);
        offer.addView(offered, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        take = chip("Download", raised, text, () -> OrrynAssist.nativeDo("languages"));
        offer.addView(take, side(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, 12));
        return offer;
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

    private TextView marked(TextView made, int start, int end, int color) {
        made.setCompoundDrawablesRelativeWithIntrinsicBounds(start, 0, end, 0);
        made.setCompoundDrawableTintList(ColorStateList.valueOf(color));
        made.setCompoundDrawablePadding(dp(8));
        made.setPadding(dp(start == 0 ? 16 : 12), 0, dp(end == 0 ? 16 : 12), 0);
        return made;
    }

    private View actions() {
        LinearLayout row = new LinearLayout(context);
        int fit = ViewGroup.LayoutParams.WRAP_CONTENT;
        pair = marked(chip("", raised, text, () -> OrrynAssist.nativeDo("unpair")),
                R.drawable.ic_panel_translate, R.drawable.ic_panel_small_close, quiet);
        screen = chip("", raised, text, () -> OrrynAssist.nativeDo(screen.isSelected() ? "unsee" : "see"));
        insert = chip("Insert", accent, onAccent, () -> OrrynAssist.nativeDo("insert"));
        copy = chip("Copy", raised, text, () -> {
            context.getSystemService(ClipboardManager.class)
                    .setPrimaryClip(ClipData.newPlainText("Orryn", answer.getText()));
            copy.setText("Copied");
        });
        for (TextView one : new TextView[] {insert, pair, screen, copy}) {
            LinearLayout.LayoutParams next = side(fit, fit, 0);
            next.setMarginEnd(dp(8));
            row.addView(one, next);
        }
        HorizontalScrollView room = new HorizontalScrollView(context);
        room.setHorizontalScrollBarEnabled(false);
        room.setPadding(dp(4), 0, 0, 0);
        room.setClipToPadding(false);
        room.addView(row);
        chips = room;
        return room;
    }

    private View dock() {
        LinearLayout row = new LinearLayout(context);
        row.setGravity(Gravity.CENTER_VERTICAL);
        FrameLayout pill = new FrameLayout(context);
        pill.setBackground(new RippleDrawable(ColorStateList.valueOf(line), shape(raised, 28), null));
        pill.setContentDescription("Type to Orryn");
        pill.setOnClickListener(view -> type(true));
        FrameLayout.LayoutParams all = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
        hint = words(16, quiet);
        hint.setText("Ask Orryn");
        hint.setGravity(Gravity.CENTER_VERTICAL);
        hint.setPadding(dp(20), 0, dp(20), 0);
        hint.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        pill.addView(hint, all);
        wave = new Wave(context);
        FrameLayout.LayoutParams middle = new FrameLayout.LayoutParams(all);
        middle.setMargins(dp(24), dp(12), dp(24), dp(12));
        pill.addView(wave, middle);
        input = new EditText(context);
        input.setBackground(null);
        input.setHint("Ask Orryn");
        input.setTextColor(text);
        input.setHintTextColor(quiet);
        input.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        input.setPadding(dp(20), 0, dp(12), 0);
        input.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
        input.setImeOptions(EditorInfo.IME_ACTION_SEND | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        input.setOnEditorActionListener((view, action, event) -> {
            send();
            return true;
        });
        input.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence before, int at, int count, int after) {}

            @Override
            public void onTextChanged(CharSequence now, int at, int before, int count) {}

            @Override
            public void afterTextChanged(Editable now) {
                face();
            }
        });
        pill.addView(input, all);
        row.addView(pill, new LinearLayout.LayoutParams(0, dp(56), 1));

        FrameLayout talk = new FrameLayout(context);
        halo = new View(context);
        halo.setBackground(shape(accent, 28));
        halo.setAlpha(0);
        talk.addView(halo, new FrameLayout.LayoutParams(dp(56), dp(56), Gravity.CENTER));
        main = icon(R.drawable.ic_panel_mic, "Talk", this::press);
        main.setPadding(dp(15), dp(15), dp(15), dp(15));
        main.setBackground(new RippleDrawable(ColorStateList.valueOf(line), shape(accent, 28), null));
        main.setImageTintList(ColorStateList.valueOf(onAccent));
        talk.addView(main, new FrameLayout.LayoutParams(dp(56), dp(56), Gravity.CENTER));
        row.addView(talk, side(56, 56, 8));
        row.setClipChildren(false);
        talk.setClipChildren(false);
        card.setClipChildren(false);
        card.setClipToPadding(false);
        return row;
    }

    private boolean written() {
        return input.getText().toString().trim().length() > 0;
    }

    private void press() {
        if (typing && (written() || !ready)) {
            send();
            return;
        }
        if (typing) {
            type(false);
        }
        OrrynAssist.nativeDo("press");
    }

    private void face() {
        boolean sound = !typing && (stage.equals("listening") || stage.equals("speaking"));
        boolean sends = typing && (written() || !ready);
        boolean rests = typing || stage.equals("idle");
        input.setVisibility(typing ? View.VISIBLE : View.GONE);
        wave.setVisibility(sound ? View.VISIBLE : View.GONE);
        wave.moves(sound);
        hint.setVisibility(typing || sound ? View.GONE : View.VISIBLE);
        main.setImageResource(sends ? R.drawable.ic_panel_send
                : rests ? R.drawable.ic_panel_mic : R.drawable.ic_panel_stop);
        main.setContentDescription(sends ? "Send" : rests ? "Talk"
                : stage.equals("listening") ? "Stop listening" : "Stop");
        main.setEnabled(ready || typing);
        main.setAlpha(ready || typing ? 1f : 0.4f);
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
        face();
        focusable(true);
        if (on) {
            OrrynAssist.nativeDo("typing");
            input.requestFocus();
        } else {
            OrrynAssist.nativeDo("typed");
            input.clearFocus();
        }
        keys(on);
    }

    private void keys(boolean on) {
        input.post(() -> {
            WindowInsetsController keyboard = input.getWindowInsetsController();
            if (keyboard == null) {
                return;
            }
            if (on) {
                keyboard.show(WindowInsets.Type.ime());
            } else {
                keyboard.hide(WindowInsets.Type.ime());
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
        stage = now.optString("stage", "idle");
        ready = now.optBoolean("ready");
        boolean idle = stage.equals("idle");
        boolean working = now.optBoolean("busy");
        String words = now.optString("answer");
        String before = answer.getText().toString();
        String two = now.optString("pair");
        String app = now.optString("screen");
        JSONObject question = now.optJSONObject("ask");
        boolean finished = !words.isEmpty() && !working;

        String next = now.optString("said").isEmpty() + "," + now.optString("doing").isEmpty() + ","
                + words.isEmpty() + "," + now.optString("problem").isEmpty() + "," + (question == null) + ","
                + now.optString("offer").isEmpty() + "," + finished;
        if (!next.equals(arrangement) && card.isLaidOut()) {
            TransitionManager.beginDelayedTransition(root, new AutoTransition()
                    .setOrdering(TransitionSet.ORDERING_TOGETHER).setDuration(180).setInterpolator(IN));
        }
        arrangement = next;

        title.setText(now.optString("title", "Ready"));
        face();
        put(said, now.optString("said"));
        said.setTextSize(TypedValue.COMPLEX_UNIT_SP, words.isEmpty() ? 20 : 14);
        said.setTextColor(words.isEmpty() ? text : quiet);
        said.setMaxLines(words.isEmpty() ? 5 : 2);
        put(doing, words.isEmpty() ? steps(now) : "");
        suggest(now.optJSONArray("ideas"));
        boolean aloud = now.optBoolean("aloud", true);
        speaker.setImageResource(aloud ? R.drawable.ic_panel_sound : R.drawable.ic_panel_sound_off);
        speaker.setContentDescription(aloud ? "Stop speaking answers" : "Speak answers");
        boolean follows = !answerRoom.canScrollVertically(1);
        put(answer, words);
        answerRoom.setVisibility(words.isEmpty() ? View.GONE : View.VISIBLE);
        if (!words.equals(before)) {
            copy.setText("Copy");
            if (words.startsWith(before) && follows) {
                answerRoom.post(() -> answerRoom.scrollTo(0, answer.getHeight()));
            } else if (!words.startsWith(before)) {
                answerRoom.scrollTo(0, 0);
            }
        }
        put(problem, now.optString("problem"));
        put(offered, now.optString("offer"));
        offer.setVisibility(now.optString("offer").isEmpty() ? View.GONE : View.VISIBLE);
        take.setVisibility(now.optBoolean("offers") ? View.VISIBLE : View.GONE);

        ask.setVisibility(question == null ? View.GONE : View.VISIBLE);
        if (question != null) {
            asking = question.optLong("id");
            put(askTitle, question.optString("title"));
            put(askText, question.optString("text"));
            put(askNote, question.optString("note"));
            accept.setText(locked ? "Unlock to decide" : question.optString("accept", "Allow"));
        }
        insert.setVisibility(finished && now.optBoolean("fills") ? View.VISIBLE : View.GONE);
        copy.setVisibility(finished ? View.VISIBLE : View.GONE);
        put(pair, two);
        screen.setSelected(!app.isEmpty());
        screen.setText(app.isEmpty() ? "This screen" : app);
        screen.setContentDescription(app.isEmpty() ? "Ask about this screen" : "Stop looking at " + app);
        marked(screen, R.drawable.ic_panel_screen, app.isEmpty() ? 0 : R.drawable.ic_panel_small_close,
                app.isEmpty() ? quiet : accent);
        screen.setVisibility(locked ? View.GONE : View.VISIBLE);
        chips.setVisibility(question == null && !(locked && !finished && two.isEmpty()) ? View.VISIBLE : View.GONE);
        if (now.optBoolean("typing") && !typing && !ready) {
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
            window.setNavigationBarContrastEnforced(false);
            window.setNavigationBarColor(Color.TRANSPARENT);
        }
    }

    @Override
    public void onShow(Bundle args, int flags) {
        super.onShow(args, flags);
        if (looking != null && card != null && args != null && args.getBoolean(LOOK)) {
            return;
        }
        OrrynAssist.session = this;
        leaving = false;
        typing = false;
        locked = context.getSystemService(KeyguardManager.class).isKeyguardLocked();
        if (args == null || !args.getBoolean(OrrynAssist.AGAIN)) {
            OrrynAssist.seen = null;
            OrrynAssist.look = new JSONObject();
            OrrynAssist.nativeOpen(locked);
        }
        arrangement = "";
        offeredIdeas = "";
        setContentView(onCreateContentView());
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
                .setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_ASSISTANT)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                .build();
        context.getSystemService(AudioManager.class).requestAudioFocus(focus);
        card.setAlpha(0);
        card.setTranslationY(dp(48));
        card.post(() -> {
            card.setTranslationX(keptX(restX));
            float rest = keptY(restY);
            card.setTranslationY(rest + dp(48));
            card.animate().alpha(1).translationY(rest).setDuration(280).setInterpolator(IN)
                    .withEndAction(card::requestLayout).start();
        });
    }

    boolean look(CountDownLatch done) {
        if (leaving || card == null) {
            return false;
        }
        looking = done;
        Bundle args = new Bundle();
        args.putBoolean(OrrynAssist.AGAIN, true);
        args.putBoolean(LOOK, true);
        show(args, WANTS);
        return true;
    }

    private void looked() {
        if (looking != null) {
            looking.countDown();
            looking = null;
        }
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
        card.animate().alpha(0).translationYBy(dp(32)).setDuration(160).setInterpolator(OUT)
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
        looked();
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
        OrrynAssist.seen = read(state);
        looked();
    }

    private static JSONArray read(AssistState state) {
        AssistStructure shown = state.getAssistStructure();
        if (shown == null || shown.getActivityComponent() == null) {
            return null;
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
        return found.length() == 0 ? null
                : new JSONArray().put(app).put(OrrynBridge.appLabel(app)).put(found.toString());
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
        private static final int STEP = 7;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final float[] levels = new float[12];
        private boolean moving;
        private float glow;

        Wave(Context context) {
            super(context);
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        }

        void moves(boolean on) {
            moving = on;
            if (!on) {
                java.util.Arrays.fill(levels, 0);
                glow = 0;
                halo.setAlpha(0);
            }
            invalidate();
        }

        @Override
        protected void onDraw(Canvas canvas) {
            if (moving) {
                OrrynAssist.nativeLevels(levels);
            }
            paint.setColor(accent);
            int bars = Math.max(1, getWidth() / dp(STEP));
            float step = getWidth() / (float) bars;
            float thick = dp(3);
            float middle = getHeight() / 2f;
            float loudest = 0;
            for (int at = 0; at < bars; at++) {
                float away = Math.abs(at - (bars - 1) / 2f) / (bars / 2f);
                float level = Math.min(1, levels[Math.min(levels.length - 1, (int) (away * levels.length))]);
                loudest = Math.max(loudest, level);
                float tall = Math.max(thick, getHeight() * level * (1 - away * 0.35f));
                float left = step * at + (step - thick) / 2;
                canvas.drawRoundRect(left, middle - tall / 2, left + thick, middle + tall / 2,
                        thick / 2, thick / 2, paint);
            }
            glow = Math.max(loudest, glow * 0.9f);
            halo.setAlpha(moving ? 0.28f : 0);
            halo.setScaleX(1 + 0.24f * glow);
            halo.setScaleY(1 + 0.24f * glow);
            if (moving) {
                postInvalidateOnAnimation();
            }
        }
    }
}
