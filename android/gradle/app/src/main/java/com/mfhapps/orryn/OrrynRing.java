package com.mfhapps.orryn;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.drawable.Drawable;
import android.os.SystemClock;
import android.view.View;

import java.util.Arrays;

final class OrrynRing extends View {
    private static final int BANDS = 12;
    private static final int PARTS = 48;
    private static final long ROUND_MS = 1_820;
    private static final long BACK_MS = 2_860;

    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final float[] levels = new float[BANDS];
    private final Drawable mark;
    private final float density;
    private String stage = "idle";
    private int color;

    OrrynRing(Context context, int color) {
        super(context);
        this.color = color;
        density = context.getResources().getDisplayMetrics().density;
        mark = context.getDrawable(R.drawable.ic_stat_orryn).mutate();
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeCap(Paint.Cap.ROUND);
    }

    void show(String now, int ink) {
        if (!now.equals(stage) || ink != color) {
            stage = now;
            color = ink;
            Arrays.fill(levels, 0);
            invalidate();
        }
    }

    private boolean hears() {
        return stage.equals("listening") || stage.equals("speaking");
    }

    private static float part(long period) {
        return SystemClock.uptimeMillis() % period / (float) period;
    }

    private static float whole(float value) {
        return value - (float) Math.floor(value);
    }

    private float level(float at) {
        float place = (1 - Math.abs(at * 2 - 1)) * (BANDS - 1);
        int low = (int) place;
        float share = place - low;
        float soft = share * share * (3 - 2 * share);
        return levels[low] + (levels[Math.min(low + 1, BANDS - 1)] - levels[low]) * soft;
    }

    private void light(float share) {
        paint.setColor(color);
        paint.setAlpha(Math.round(Math.max(0, Math.min(1, share)) * 255));
    }

    @Override
    protected void onDraw(Canvas canvas) {
        boolean moves = ValueAnimator.areAnimatorsEnabled();
        if (hears()) {
            OrrynAssist.nativeLevels(levels);
        }
        float side = Math.min(getWidth(), getHeight());
        boolean small = side < 90 * density;
        canvas.save();
        canvas.translate(getWidth() / 2f, getHeight() / 2f);
        ticks(canvas, side, small, moves);
        orbit(canvas, side, small, moves);
        canvas.restore();
        int half = Math.round(side * 0.17f);
        int x = getWidth() / 2;
        int y = getHeight() / 2;
        mark.setBounds(x - half, y - half, x + half, y + half);
        mark.setTint(color);
        mark.draw(canvas);
        if (hears() || moves && stage.equals("thinking")) {
            postInvalidateOnAnimation();
        }
    }

    private void ticks(Canvas canvas, float side, boolean small, boolean moves) {
        int count = small ? 36 : 96;
        float inner = side * 0.355f;
        float sweep = moves ? part(ROUND_MS) : 0.25f;
        paint.setStrokeWidth(Math.max(side * 0.0068f, (small ? 1.4f : 1) * density));
        for (int index = 0; index < count; index++) {
            float at = index / (float) count;
            boolean quarter = index % (count / 4) == 0;
            float loud = level(at);
            float length = quarter ? 0.046f : 0.030f;
            float shown = quarter ? 0.60f : 0.30f;
            switch (stage) {
                case "listening":
                    length += loud * 0.075f;
                    shown = 0.45f + loud * 0.55f;
                    break;
                case "thinking":
                    float tail = (float) Math.pow(1 - whole(sweep - at), 5);
                    length += tail * 0.035f;
                    shown = 0.22f + tail * 0.78f;
                    break;
                case "speaking":
                    length += loud * 0.105f;
                    shown = 0.65f + loud * 0.35f;
                    break;
                case "waiting":
                    length += quarter ? 0.03f : 0;
                    shown = quarter ? 1 : 0.35f;
                    break;
                default:
                    break;
            }
            light(shown);
            canvas.drawLine(0, -inner, 0, -inner - side * length, paint);
            canvas.rotate(360f / count);
        }
    }

    private void orbit(Canvas canvas, float side, boolean small, boolean moves) {
        float far = side * 0.29f;
        paint.setStrokeWidth(Math.max(side * 0.0072f, (small ? 1.4f : 1) * density));
        if (stage.equals("thinking") || stage.equals("waiting")) {
            paint.setStrokeCap(Paint.Cap.BUTT);
            float turned = moves ? part(BACK_MS) : 0;
            for (int at = 0; at < PARTS; at++) {
                float from = at / (float) PARTS;
                boolean bright = Math.abs(whole(from * 4 + 0.5f) - 0.5f) < 0.14f;
                light(stage.equals("waiting") ? bright ? 0.9f : 0.16f
                        : 0.16f + 0.8f * (float) Math.pow(1 - whole(from * 2 + turned * 2), 3));
                canvas.drawArc(-far, -far, far, far, from * 360 - 90, 360f / PARTS + 0.4f, false, paint);
            }
            paint.setStrokeCap(Paint.Cap.ROUND);
            return;
        }
        float loud = 0;
        for (float one : levels) {
            loud += one / BANDS;
        }
        light(stage.equals("listening") ? 0.22f + loud * 0.7f : stage.equals("speaking") ? 0.4f + loud * 0.6f : 0.16f);
        canvas.drawCircle(0, 0, far, paint);
    }
}
