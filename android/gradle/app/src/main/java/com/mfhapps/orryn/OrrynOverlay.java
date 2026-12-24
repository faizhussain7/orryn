package com.mfhapps.orryn;

import android.accessibilityservice.AccessibilityService;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.RectF;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.content.res.ColorStateList;
import android.os.Handler;
import android.os.Looper;
import android.text.StaticLayout;
import android.text.TextPaint;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.WindowManager;
import android.widget.TextView;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

final class OrrynOverlay {
    private static final int AMBER = 0xFFE5A446;
    private static final int GLOW = 0x1FE5A446;
    private static final int NIGHT = 0xF5141210;
    private static final int PAPER = 0xFFF4EFE6;
    private static final int THROUGH = WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
            | WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE;

    private final AccessibilityService service;
    private final WindowManager windows;
    private final Handler main = new Handler(Looper.getMainLooper());
    private TextView stop;
    private WindowManager.LayoutParams place;
    private Marks marks;

    OrrynOverlay(AccessibilityService service) {
        this.service = service;
        this.windows = service.getSystemService(WindowManager.class);
    }

    private static float dots(Context context, float size) {
        return TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, size,
                context.getResources().getDisplayMetrics());
    }

    private void onMain(Runnable work) {
        CountDownLatch done = new CountDownLatch(1);
        main.post(() -> {
            try {
                work.run();
            } catch (RuntimeException gone) {
                stop = null;
                marks = null;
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

    void working(boolean on, Runnable stopped) {
        onMain(() -> {
            if (stop != null) {
                windows.removeView(stop);
                stop = null;
            }
            if (!on) {
                return;
            }
            TextView pill = new TextView(service);
            pill.setText(R.string.stop_working);
            pill.setTextColor(PAPER);
            pill.setTextSize(14);
            pill.setGravity(Gravity.CENTER);
            int side = (int) dots(service, 20);
            pill.setPadding(side, 0, side, 0);
            pill.setMinHeight((int) dots(service, 48));
            GradientDrawable shape = new GradientDrawable();
            shape.setColor(NIGHT);
            shape.setCornerRadius(dots(service, 24));
            shape.setStroke((int) dots(service, 1), AMBER);
            pill.setBackground(new RippleDrawable(ColorStateList.valueOf(0x33E5A446), shape, null));
            pill.setOnClickListener(tapped -> {
                pill.setEnabled(false);
                stopped.run();
            });
            place = new WindowManager.LayoutParams(WindowManager.LayoutParams.WRAP_CONTENT,
                    WindowManager.LayoutParams.WRAP_CONTENT,
                    WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
                    WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE, PixelFormat.TRANSLUCENT);
            place.gravity = Gravity.TOP | Gravity.CENTER_HORIZONTAL;
            place.y = (int) dots(service, 8);
            windows.addView(pill, place);
            stop = pill;
        });
    }

    void aside(boolean on) {
        if (stop == null) {
            return;
        }
        onMain(() -> {
            if (stop == null) {
                return;
            }
            int plain = WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE;
            place.flags = on ? THROUGH : plain;
            stop.setVisibility(on ? View.INVISIBLE : View.VISIBLE);
            windows.updateViewLayout(stop, place);
        });
    }

    void mark(RectF around, String say) {
        onMain(() -> {
            if (marks != null) {
                windows.removeView(marks);
                marks = null;
            }
            if (around == null) {
                return;
            }
            Marks view = new Marks(service, around, say);
            WindowManager.LayoutParams whole = new WindowManager.LayoutParams(
                    WindowManager.LayoutParams.MATCH_PARENT,
                    WindowManager.LayoutParams.MATCH_PARENT,
                    WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
                    THROUGH | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN
                            | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
                    PixelFormat.TRANSLUCENT);
            whole.layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
            whole.setFitInsetsTypes(0);
            windows.addView(view, whole);
            marks = view;
        });
    }

    private static final class Marks extends View {
        private final RectF around;
        private final String say;
        private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint line = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final TextPaint words = new TextPaint(Paint.ANTI_ALIAS_FLAG);

        Marks(Context context, RectF around, String say) {
            super(context);
            this.around = new RectF(around);
            this.around.inset(-dots(context, 6), -dots(context, 6));
            this.say = say;
            setBackgroundColor(Color.TRANSPARENT);
            line.setStyle(Paint.Style.STROKE);
            line.setStrokeWidth(dots(context, 3));
            line.setColor(AMBER);
            words.setColor(PAPER);
            words.setTextSize(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 16,
                    context.getResources().getDisplayMetrics()));
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float round = dots(getContext(), 14);
            fill.setColor(GLOW);
            canvas.drawRoundRect(around, round, round, fill);
            canvas.drawRoundRect(around, round, round, line);
            if (say.isEmpty()) {
                return;
            }
            float side = dots(getContext(), 16);
            float inner = dots(getContext(), 12);
            int most = (int) (getWidth() - side * 2 - inner * 2);
            int wide = Math.min(most, (int) Math.ceil(words.measureText(say)));
            StaticLayout text = StaticLayout.Builder
                    .obtain(say, 0, say.length(), words, Math.max(1, wide)).build();
            float width = wide + inner * 2;
            float height = text.getHeight() + inner * 2;
            float left = Math.max(side, Math.min(getWidth() - side - width, around.centerX() - width / 2));
            float below = around.bottom + inner;
            float top = below + height < getHeight() - side * 3 ? below : around.top - inner - height;
            RectF card = new RectF(left, top, left + width, top + height);
            fill.setColor(NIGHT);
            canvas.drawRoundRect(card, round, round, fill);
            canvas.save();
            canvas.translate(left + inner, top + inner);
            text.draw(canvas);
            canvas.restore();
        }
    }
}
