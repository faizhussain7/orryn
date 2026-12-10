package com.mfhapps.orryn;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Process;
import android.view.Choreographer;
import android.view.GestureDetector;
import android.view.HapticFeedbackConstants;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.InputMethodManager;
import android.widget.FrameLayout;
import android.widget.Toast;

import java.util.concurrent.atomic.AtomicBoolean;

public class BrowserActivity extends Activity implements SurfaceHolder.Callback {
    static final String EXTRA_URL = "url";

    private final Handler main = new Handler(Looper.getMainLooper());
    private final AtomicBoolean waking = new AtomicBoolean();
    private final AtomicBoolean drawing = new AtomicBoolean();
    private BrowserView view;
    private boolean started;
    private GestureDetector gestures;
    private boolean held;

    boolean secluded() {
        return false;
    }

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        try {
            System.loadLibrary("orrynbrowser");
        } catch (UnsatisfiedLinkError missing) {
            external(getIntent().getStringExtra(EXTRA_URL));
            finish();
            return;
        }
        if (secluded()) {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        }
        gestures = new GestureDetector(this, new GestureDetector.SimpleOnGestureListener() {
            @Override
            public void onLongPress(MotionEvent event) {
                if (event.getPointerCount() == 1) {
                    held = true;
                    nativeTouch(3, event.getPointerId(0), event.getX(), event.getY());
                    view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
                    nativeLongPress(event.getX(), event.getY());
                }
            }
        });
        view = new BrowserView(this);
        view.getHolder().addCallback(this);
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(dark() ? Color.rgb(11, 11, 12) : Color.rgb(246, 244, 240));
        root.addView(view);
        root.setOnApplyWindowInsetsListener((target, insets) -> {
            Insets edges = insets.getInsets(WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            target.setPadding(edges.left, edges.top, edges.right, edges.bottom);
            return WindowInsets.CONSUMED;
        });
        setContentView(root);
    }

    private boolean dark() {
        return (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        String url = intent.getStringExtra(EXTRA_URL);
        if (started && url != null) {
            nativeOpen(url);
        }
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        float density = getResources().getDisplayMetrics().density;
        if (started) {
            nativeSurface(holder.getSurface(), width, height, density);
        } else {
            started = true;
            String url = getIntent().getStringExtra(EXTRA_URL);
            nativeStart(holder.getSurface(), width, height, density, url == null ? "" : url,
                    getDir("browser", Context.MODE_PRIVATE).getAbsolutePath(), dark(),
                    secluded());
        }
        redraw();
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        if (started) {
            nativeSurfaceGone();
        }
    }

    boolean touch(MotionEvent event) {
        int action = event.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            held = false;
        }
        gestures.onTouchEvent(event);
        if (held) {
            return true;
        }
        if (action == MotionEvent.ACTION_MOVE || action == MotionEvent.ACTION_CANCEL) {
            int kind = action == MotionEvent.ACTION_MOVE ? 1 : 3;
            for (int i = 0; i < event.getPointerCount(); i++) {
                nativeTouch(kind, event.getPointerId(i), event.getX(i), event.getY(i));
            }
            return true;
        }
        int index = event.getActionIndex();
        boolean down = action == MotionEvent.ACTION_DOWN
                || action == MotionEvent.ACTION_POINTER_DOWN;
        nativeTouch(down ? 0 : 2, event.getPointerId(index), event.getX(index), event.getY(index));
        return true;
    }

    boolean key(KeyEvent event) {
        int code = event.getKeyCode();
        if (code == KeyEvent.KEYCODE_BACK) {
            return false;
        }
        boolean down = event.getAction() == KeyEvent.ACTION_DOWN;
        if (code == KeyEvent.KEYCODE_ENTER || code == KeyEvent.KEYCODE_DEL
                || code == KeyEvent.KEYCODE_FORWARD_DEL || code == KeyEvent.KEYCODE_TAB
                || (code >= KeyEvent.KEYCODE_DPAD_UP && code <= KeyEvent.KEYCODE_DPAD_RIGHT)) {
            if (down) {
                nativeKey(code);
            }
            return true;
        }
        int unicode = event.getUnicodeChar();
        if (unicode == 0) {
            return false;
        }
        if (down) {
            nativeText(new String(Character.toChars(unicode)));
        }
        return true;
    }

    void type(String text) {
        nativeText(text);
    }

    void erase(int code, int times) {
        for (int i = 0; i < times; i++) {
            nativeKey(code);
        }
    }

    void wake() {
        if (waking.compareAndSet(false, true)) {
            main.post(() -> {
                waking.set(false);
                nativeSpin();
            });
        }
    }

    void redraw() {
        if (drawing.compareAndSet(false, true)) {
            main.post(() -> Choreographer.getInstance().postFrameCallback(time -> {
                drawing.set(false);
                nativePaint();
            }));
        }
    }

    void keyboard(boolean visible) {
        main.post(() -> {
            InputMethodManager input = getSystemService(InputMethodManager.class);
            if (visible) {
                view.requestFocus();
                input.showSoftInput(view, 0);
            } else {
                input.hideSoftInputFromWindow(view.getWindowToken(), 0);
            }
        });
    }

    void external(String url) {
        if (url == null || url.isEmpty()) {
            return;
        }
        main.post(() -> {
            Intent open = new Intent(Intent.ACTION_VIEW, Uri.parse(url));
            try {
                startActivity(Intent.createChooser(open, null));
            } catch (ActivityNotFoundException none) {
                Toast.makeText(this, "No app can open this link", Toast.LENGTH_SHORT).show();
            }
        });
    }

    void copy(String text) {
        main.post(() -> {
            ClipboardManager board = getSystemService(ClipboardManager.class);
            board.setPrimaryClip(ClipData.newPlainText("Link", text));
        });
    }

    void share(String url) {
        main.post(() -> {
            Intent send = new Intent(Intent.ACTION_SEND)
                    .setType("text/plain")
                    .putExtra(Intent.EXTRA_TEXT, url);
            startActivity(Intent.createChooser(send, null));
        });
    }

    String paste() {
        ClipboardManager board = getSystemService(ClipboardManager.class);
        ClipData clip = board.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) {
            return "";
        }
        CharSequence text = clip.getItemAt(0).coerceToText(this);
        return text == null ? "" : text.toString();
    }

    void fullscreen(boolean on) {
        main.post(() -> {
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
        });
    }

    void privateWindow() {
        main.post(() -> startActivity(new Intent(this, PrivateBrowserActivity.class)));
    }

    void quit() {
        main.post(this::finish);
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (!started || !nativeBack()) {
            finish();
        }
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        if (isFinishing() && started) {
            nativeStop();
            Process.killProcess(Process.myPid());
        }
    }

    private native void nativeStart(Object surface, int width, int height, float density,
            String url, String data, boolean dark, boolean secluded);

    private native void nativeLongPress(float x, float y);

    private native void nativeSurface(Object surface, int width, int height, float density);

    private native void nativeSurfaceGone();

    private native void nativeSpin();

    private native void nativePaint();

    private native void nativeTouch(int action, int id, float x, float y);

    private native void nativeText(String text);

    private native void nativeKey(int code);

    private native boolean nativeBack();

    private native void nativeOpen(String url);

    private native void nativeStop();
}
