package com.mfhapps.orryn;

import android.accessibilityservice.AccessibilityService;
import android.app.NotificationManager;
import android.bluetooth.BluetoothManager;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraManager;
import android.media.AudioManager;
import android.net.Uri;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.provider.AlarmClock;
import android.provider.Settings;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

final class OrrynControls {
    private static final String DONE = "done";
    private static final String ALLOW = "allow";
    private static final String UNABLE = "unable";
    private static final int BRIGHTEST = 255;

    private static final CountDownLatch torchKnown = new CountDownLatch(1);
    private static boolean watchingTorch;
    private static volatile boolean torchOn;

    private OrrynControls() {}

    static String state(Context app, String name) throws Exception {
        switch (name) {
            case "theme":
                int night = app.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
                return night == Configuration.UI_MODE_NIGHT_YES ? "dark" : "light";
            case "volume":
                AudioManager audio = app.getSystemService(AudioManager.class);
                int stream = AudioManager.STREAM_MUSIC;
                return audio.isStreamMute(stream) ? "mute"
                        : percent(audio.getStreamVolume(stream), audio.getStreamMaxVolume(stream));
            case "brightness":
                return percent(Settings.System.getInt(app.getContentResolver(),
                        Settings.System.SCREEN_BRIGHTNESS), BRIGHTEST);
            case "wifi":
                return onOff(app.getSystemService(WifiManager.class).isWifiEnabled());
            case "bluetooth":
                return onOff(app.getSystemService(BluetoothManager.class).getAdapter().isEnabled());
            case "battery_saver":
                return onOff(app.getSystemService(PowerManager.class).isPowerSaveMode());
            case "flashlight":
                torch(app);
                return onOff(torchOn);
            case "ringer":
                switch (app.getSystemService(AudioManager.class).getRingerMode()) {
                    case AudioManager.RINGER_MODE_SILENT: return "silent";
                    case AudioManager.RINGER_MODE_VIBRATE: return "vibrate";
                    default: return "normal";
                }
            case "do_not_disturb":
                return onOff(app.getSystemService(NotificationManager.class).getCurrentInterruptionFilter()
                        != NotificationManager.INTERRUPTION_FILTER_ALL);
            default:
                return null;
        }
    }

    static String set(Context app, String name, String value) throws Exception {
        switch (name) {
            case "volume":
                boolean level = Character.isDigit(value.charAt(0));
                return OrrynSound.volume(app, level ? "to" : value, level ? Integer.parseInt(value) : 0)
                        ? DONE : UNABLE;
            case "music":
                return OrrynSound.media(app, value) && (!value.equals("play") || OrrynSound.plays(app))
                        ? DONE : UNABLE;
            case "alarm":
                String[] time = value.split(":");
                return start(app, new Intent(AlarmClock.ACTION_SET_ALARM)
                        .putExtra(AlarmClock.EXTRA_HOUR, Integer.parseInt(time[0]))
                        .putExtra(AlarmClock.EXTRA_MINUTES, Integer.parseInt(time[1]))
                        .putExtra(AlarmClock.EXTRA_SKIP_UI, true)) ? DONE : UNABLE;
            case "brightness":
                if (!Settings.System.canWrite(app)) {
                    return permit(app, new Intent(Settings.ACTION_MANAGE_WRITE_SETTINGS,
                            Uri.fromParts("package", app.getPackageName(), null)));
                }
                Settings.System.putInt(app.getContentResolver(), Settings.System.SCREEN_BRIGHTNESS_MODE,
                        Settings.System.SCREEN_BRIGHTNESS_MODE_MANUAL);
                int bright = Math.max(1, Math.round(BRIGHTEST * Integer.parseInt(value) / 100f));
                return Settings.System.putInt(app.getContentResolver(),
                        Settings.System.SCREEN_BRIGHTNESS, bright) ? DONE : UNABLE;
            case "flashlight":
                String lamp = torch(app);
                if (lamp == null) {
                    return UNABLE;
                }
                app.getSystemService(CameraManager.class).setTorchMode(lamp, value.equals("on"));
                return DONE;
            case "ringer":
                if (value.equals("silent") && !mayQuiet(app)) {
                    return permit(app, new Intent(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS));
                }
                app.getSystemService(AudioManager.class).setRingerMode(
                        value.equals("silent") ? AudioManager.RINGER_MODE_SILENT
                                : value.equals("vibrate") ? AudioManager.RINGER_MODE_VIBRATE
                                : AudioManager.RINGER_MODE_NORMAL);
                return DONE;
            case "do_not_disturb":
                if (!mayQuiet(app)) {
                    return permit(app, new Intent(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS));
                }
                app.getSystemService(NotificationManager.class).setInterruptionFilter(
                        value.equals("on") ? NotificationManager.INTERRUPTION_FILTER_PRIORITY
                                : NotificationManager.INTERRUPTION_FILTER_ALL);
                return DONE;
            case "lock_screen":
                if (!OrrynControlService.allowed(app)) {
                    return permit(app, new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS));
                }
                return OrrynControlService.global(AccessibilityService.GLOBAL_ACTION_LOCK_SCREEN)
                        ? DONE : UNABLE;
            default:
                return UNABLE;
        }
    }

    static boolean page(Context app, String name) {
        switch (name) {
            case "appearance":
                return show(app, "android.settings.DARK_THEME_SETTINGS")
                        || show(app, Settings.ACTION_DISPLAY_SETTINGS);
            case "display": return show(app, Settings.ACTION_DISPLAY_SETTINGS);
            case "sound": return show(app, Settings.ACTION_SOUND_SETTINGS);
            case "wifi":
                return Build.VERSION.SDK_INT >= 29 && show(app, Settings.Panel.ACTION_WIFI)
                        || show(app, Settings.ACTION_WIFI_SETTINGS);
            case "bluetooth": return show(app, Settings.ACTION_BLUETOOTH_SETTINGS);
            case "network": return show(app, Settings.ACTION_WIRELESS_SETTINGS);
            case "notifications":
                return show(app, "android.settings.NOTIFICATION_SETTINGS")
                        || show(app, Settings.ACTION_SETTINGS);
            case "battery": return show(app, Intent.ACTION_POWER_USAGE_SUMMARY);
            case "battery_saver":
                return show(app, Settings.ACTION_BATTERY_SAVER_SETTINGS)
                        || show(app, Intent.ACTION_POWER_USAGE_SUMMARY);
            case "keyboard":
            case "mouse": return show(app, Settings.ACTION_INPUT_METHOD_SETTINGS);
            case "language": return show(app, Settings.ACTION_LOCALE_SETTINGS);
            case "date": return show(app, Settings.ACTION_DATE_SETTINGS);
            case "storage": return show(app, Settings.ACTION_INTERNAL_STORAGE_SETTINGS);
            case "accessibility": return show(app, Settings.ACTION_ACCESSIBILITY_SETTINGS);
            case "wallpaper": return show(app, Intent.ACTION_SET_WALLPAPER);
            case "update":
                return show(app, "android.settings.SYSTEM_UPDATE_SETTINGS")
                        || show(app, Settings.ACTION_DEVICE_INFO_SETTINGS);
            default: return false;
        }
    }

    private static boolean show(Context app, String action) {
        return start(app, new Intent(action));
    }

    private static boolean start(Context app, Intent page) {
        try {
            app.startActivity(page.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            return true;
        } catch (RuntimeException missing) {
            return false;
        }
    }

    private static String permit(Context app, Intent page) {
        return start(app, page) ? ALLOW : UNABLE;
    }

    private static boolean mayQuiet(Context app) {
        return app.getSystemService(NotificationManager.class).isNotificationPolicyAccessGranted();
    }

    private static String percent(int now, int most) {
        return String.valueOf(Math.round(now * 100f / Math.max(most, 1)));
    }

    private static String onOff(boolean on) {
        return on ? "on" : "off";
    }

    private static synchronized String torch(Context app) throws Exception {
        CameraManager cameras = app.getSystemService(CameraManager.class);
        for (String id : cameras.getCameraIdList()) {
            CameraCharacteristics about = cameras.getCameraCharacteristics(id);
            Integer facing = about.get(CameraCharacteristics.LENS_FACING);
            if (Boolean.TRUE.equals(about.get(CameraCharacteristics.FLASH_INFO_AVAILABLE))
                    && facing != null && facing == CameraCharacteristics.LENS_FACING_BACK) {
                watchTorch(cameras, id);
                return id;
            }
        }
        return null;
    }

    private static void watchTorch(CameraManager cameras, String lamp) throws InterruptedException {
        if (!watchingTorch) {
            watchingTorch = true;
            cameras.registerTorchCallback(new CameraManager.TorchCallback() {
                @Override
                public void onTorchModeChanged(String id, boolean on) {
                    if (id.equals(lamp)) {
                        torchOn = on;
                        torchKnown.countDown();
                    }
                }
            }, new Handler(Looper.getMainLooper()));
        }
        torchKnown.await(400, TimeUnit.MILLISECONDS);
    }
}
