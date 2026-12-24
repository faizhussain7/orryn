package com.mfhapps.orryn;

import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.media.audiofx.AcousticEchoCanceler;
import android.media.audiofx.AudioEffect;
import android.os.LocaleList;
import android.os.Bundle;
import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;

import org.json.JSONArray;

import java.io.File;
import java.util.Locale;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

final class OrrynVoice {
    private static final long WAIT_SECONDS = 20;
    private static TextToSpeech speaker;
    private static AcousticEchoCanceler canceler;

    private OrrynVoice() {}

    static JSONArray appNames(Context app) {
        PackageManager packages = app.getPackageManager();
        JSONArray names = new JSONArray();
        Intent launcher = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER);
        for (ResolveInfo found : packages.queryIntentActivities(launcher, 0)) {
            names.put(found.loadLabel(packages).toString());
        }
        return names;
    }

    static JSONArray languages() {
        LocaleList list = LocaleList.getDefault();
        JSONArray tags = new JSONArray();
        for (int at = 0; at < list.size(); at++) {
            tags.put(list.get(at).toLanguageTag());
        }
        return tags;
    }

    static synchronized boolean removeEcho(int session) {
        if (canceler != null) {
            canceler.release();
            canceler = null;
        }
        if (session > 0 && AcousticEchoCanceler.isAvailable()) {
            canceler = AcousticEchoCanceler.create(session);
        }
        return canceler != null && canceler.setEnabled(true) == AudioEffect.SUCCESS;
    }

    static synchronized boolean speakToFile(Context app, String language, String text, float pace, String path)
            throws InterruptedException {
        if (speaker == null) {
            CountDownLatch ready = new CountDownLatch(1);
            int[] status = {TextToSpeech.ERROR};
            TextToSpeech made = new TextToSpeech(app, result -> {
                status[0] = result;
                ready.countDown();
            });
            if (!ready.await(WAIT_SECONDS, TimeUnit.SECONDS) || status[0] != TextToSpeech.SUCCESS) {
                made.shutdown();
                return false;
            }
            speaker = made;
        }
        if (speaker.setLanguage(Locale.forLanguageTag(language)) < TextToSpeech.LANG_AVAILABLE) {
            return false;
        }
        speaker.setSpeechRate(pace);
        CountDownLatch written = new CountDownLatch(1);
        boolean[] good = {false};
        speaker.setOnUtteranceProgressListener(new UtteranceProgressListener() {
            @Override
            public void onStart(String id) {}

            @Override
            public void onDone(String id) {
                if (path.equals(id)) {
                    good[0] = true;
                    written.countDown();
                }
            }

            @Override
            public void onError(String id) {
                if (path.equals(id)) {
                    written.countDown();
                }
            }
        });
        int queued = speaker.synthesizeToFile(text, new Bundle(), new File(path), path);
        return queued == TextToSpeech.SUCCESS && written.await(WAIT_SECONDS, TimeUnit.SECONDS) && good[0];
    }
}
