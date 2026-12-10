package com.mfhapps.orryn;

public final class PrivateBrowserActivity extends BrowserActivity {
    @Override
    boolean secluded() {
        return true;
    }
}
