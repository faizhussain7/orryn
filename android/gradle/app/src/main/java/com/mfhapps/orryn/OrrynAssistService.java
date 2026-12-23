package com.mfhapps.orryn;

import android.os.Bundle;
import android.service.voice.VoiceInteractionService;

public final class OrrynAssistService extends VoiceInteractionService {
    @Override
    public void onReady() {
        super.onReady();
        OrrynAssist.service = this;
        if (OrrynAssist.listening(this)) {
            OrrynListenService.set(this, true);
        }
    }

    @Override
    public void onLaunchVoiceAssistFromKeyguard() {
        showSession(new Bundle(), 0);
    }

    @Override
    public void onShutdown() {
        OrrynAssist.service = null;
        OrrynListenService.set(this, false);
        super.onShutdown();
    }

    @Override
    public void onDestroy() {
        if (OrrynAssist.service == this) {
            OrrynAssist.service = null;
        }
        super.onDestroy();
    }
}
