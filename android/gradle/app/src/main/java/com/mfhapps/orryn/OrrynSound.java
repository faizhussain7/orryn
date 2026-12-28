package com.mfhapps.orryn;

import android.content.Context;
import android.media.AudioManager;
import android.os.SystemClock;
import android.view.KeyEvent;

final class OrrynSound {
    private static final int STARTS_WITHIN = 2000;
    private static final int LOOK_EVERY = 100;

    private OrrynSound() {}

    static boolean media(Context app, String action) {
        int key;
        switch (action) {
            case "play": key = KeyEvent.KEYCODE_MEDIA_PLAY; break;
            case "pause": key = KeyEvent.KEYCODE_MEDIA_PAUSE; break;
            case "next": key = KeyEvent.KEYCODE_MEDIA_NEXT; break;
            case "previous": key = KeyEvent.KEYCODE_MEDIA_PREVIOUS; break;
            default: return false;
        }
        AudioManager audio = app.getSystemService(AudioManager.class);
        long now = SystemClock.uptimeMillis();
        audio.dispatchMediaKeyEvent(new KeyEvent(now, now, KeyEvent.ACTION_DOWN, key, 0));
        audio.dispatchMediaKeyEvent(new KeyEvent(now, now, KeyEvent.ACTION_UP, key, 0));
        return true;
    }

    static boolean plays(Context app) throws InterruptedException {
        AudioManager audio = app.getSystemService(AudioManager.class);
        for (int wait = 0; wait < STARTS_WITHIN; wait += LOOK_EVERY) {
            if (audio.isMusicActive()) {
                return true;
            }
            Thread.sleep(LOOK_EVERY);
        }
        return audio.isMusicActive();
    }

    static boolean volume(Context app, String action, int level) {
        AudioManager audio = app.getSystemService(AudioManager.class);
        int stream = AudioManager.STREAM_MUSIC;
        int show = AudioManager.FLAG_SHOW_UI;
        switch (action) {
            case "up": audio.adjustStreamVolume(stream, AudioManager.ADJUST_RAISE, show); break;
            case "down": audio.adjustStreamVolume(stream, AudioManager.ADJUST_LOWER, show); break;
            case "mute": audio.adjustStreamVolume(stream, AudioManager.ADJUST_MUTE, show); break;
            case "unmute": audio.adjustStreamVolume(stream, AudioManager.ADJUST_UNMUTE, show); break;
            case "to":
                int most = audio.getStreamMaxVolume(stream);
                audio.setStreamVolume(stream, Math.round(most * Math.min(level, 100) / 100f), show);
                break;
            default: return false;
        }
        return true;
    }
}
