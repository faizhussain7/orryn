package com.mfhapps.orryn;

import android.annotation.SuppressLint;
import android.text.InputType;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceView;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;

@SuppressLint("ViewConstructor")
final class BrowserView extends SurfaceView {
    private final BrowserActivity browser;

    BrowserView(BrowserActivity browser) {
        super(browser);
        this.browser = browser;
        setFocusable(true);
        setFocusableInTouchMode(true);
    }

    @Override
    @SuppressLint("ClickableViewAccessibility")
    public boolean onTouchEvent(MotionEvent event) {
        return browser.touch(event);
    }

    @Override
    public boolean onKeyDown(int code, KeyEvent event) {
        return browser.key(event) || super.onKeyDown(code, event);
    }

    @Override
    public boolean onKeyUp(int code, KeyEvent event) {
        return browser.key(event) || super.onKeyUp(code, event);
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return true;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        info.inputType = InputType.TYPE_CLASS_TEXT
                | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
                | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        info.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_ACTION_GO;
        return new BaseInputConnection(this, false) {
            @Override
            public boolean commitText(CharSequence text, int position) {
                browser.type(text.toString());
                return true;
            }

            @Override
            public boolean deleteSurroundingText(int before, int after) {
                browser.erase(KeyEvent.KEYCODE_DEL, before);
                browser.erase(KeyEvent.KEYCODE_FORWARD_DEL, after);
                return true;
            }

            @Override
            public boolean performEditorAction(int action) {
                browser.erase(KeyEvent.KEYCODE_ENTER, 1);
                return true;
            }

            @Override
            public boolean sendKeyEvent(KeyEvent event) {
                return browser.key(event) || super.sendKeyEvent(event);
            }
        };
    }
}
