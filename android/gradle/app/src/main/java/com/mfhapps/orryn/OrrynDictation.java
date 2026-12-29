package com.mfhapps.orryn;

import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.RemoteException;
import android.speech.RecognitionService;
import android.speech.RecognizerIntent;
import android.speech.SpeechRecognizer;

import java.util.ArrayList;
import java.util.List;

public final class OrrynDictation extends RecognitionService {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static volatile OrrynDictation running;

    private Callback listener;
    private long id;

    private static native void nativeStart(long id, String language);

    private static native void nativeStop(long id, boolean cancel);

    static boolean hearing() {
        return running != null;
    }

    static boolean heard(long id, String kind, String text) {
        MAIN.post(() -> {
            OrrynDictation now = running;
            if (now != null && now.id == id && now.listener != null) {
                try {
                    now.tell(kind, text);
                } catch (RemoteException gone) {
                    now.listener = null;
                    nativeStop(id, true);
                }
            }
        });
        return true;
    }

    @Override
    protected void onStartListening(Intent intent, Callback callback) {
        running = this;
        listener = callback;
        id = System.nanoTime();
        String language = intent.getStringExtra(RecognizerIntent.EXTRA_LANGUAGE);
        nativeStart(id, language == null ? "" : language);
    }

    @Override
    protected void onStopListening(Callback callback) {
        nativeStop(id, false);
    }

    @Override
    protected void onCancel(Callback callback) {
        listener = null;
        nativeStop(id, true);
    }

    @Override
    public void onDestroy() {
        nativeStop(id, true);
        if (running == this) {
            running = null;
        }
        super.onDestroy();
    }

    private static Bundle words(String text) {
        Bundle found = new Bundle();
        found.putStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION, new ArrayList<>(List.of(text)));
        return found;
    }

    private void tell(String kind, String text) throws RemoteException {
        Callback to = listener;
        switch (kind) {
            case "ready":
                to.readyForSpeech(new Bundle());
                return;
            case "began":
                to.beginningOfSpeech();
                return;
            case "part":
                to.partialResults(words(text));
                return;
            case "done":
                to.endOfSpeech();
                to.results(words(text));
                break;
            case "nothing":
                to.error(SpeechRecognizer.ERROR_NO_MATCH);
                break;
            case "busy":
                to.error(SpeechRecognizer.ERROR_RECOGNIZER_BUSY);
                break;
            default:
                to.error(SpeechRecognizer.ERROR_CLIENT);
        }
        listener = null;
    }
}
