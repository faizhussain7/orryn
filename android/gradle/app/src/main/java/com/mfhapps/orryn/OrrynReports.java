package com.mfhapps.orryn;

import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.content.ContentResolver;
import android.content.Context;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.hardware.Sensor;
import android.hardware.SensorManager;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraManager;
import android.media.AudioDeviceInfo;
import android.media.AudioManager;
import android.net.Uri;
import android.os.Build;
import android.provider.MediaStore;
import android.telephony.TelephonyManager;

import java.util.List;
import java.util.Set;

final class OrrynReports {
    static String listPhotos(Context activity, int limit) {
        int cap = Math.max(1, Math.min(limit, 12));
        ContentResolver cr = activity.getContentResolver();
        StringBuilder sb = new StringBuilder();
        Cursor cursor = null;
        try {
            cursor = cr.query(
                MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
                new String[]{
                    MediaStore.Images.Media.DISPLAY_NAME,
                    MediaStore.Images.Media.SIZE,
                    MediaStore.Images.Media.DATE_ADDED,
                    MediaStore.Images.Media.WIDTH,
                    MediaStore.Images.Media.HEIGHT
                },
                null,
                null,
                MediaStore.Images.Media.DATE_ADDED + " DESC"
            );
            if (cursor == null) return "TOTAL|0";
            int total = cursor.getCount();
            sb.append("TOTAL|").append(total);
            int count = 0;
            while (cursor.moveToNext() && count < cap) {
                count++;
                String name = clean(cursor.getString(0));
                long size = cursor.getLong(1);
                long dateSec = cursor.getLong(2);
                int w = cursor.getInt(3);
                int h = cursor.getInt(4);
                sb.append("\n")
                  .append(name).append("|")
                  .append(size).append("|")
                  .append(dateSec).append("|")
                  .append(w).append("x").append(h);
            }
        } catch (Exception e) {
            return "ERR:" + clean(e.getMessage());
        } finally {
            if (cursor != null) cursor.close();
        }
        return sb.toString();
    }

    static String bluetoothInfo(Context activity) {
        StringBuilder sb = new StringBuilder();
        try {
            BluetoothManager bm = (BluetoothManager) activity.getSystemService(Context.BLUETOOTH_SERVICE);
            BluetoothAdapter adapter = bm != null ? bm.getAdapter() : null;
            if (adapter == null) {
                return "STATE|Unavailable";
            }
            sb.append("STATE|").append(adapter.isEnabled() ? "On" : "Off");
            Set<BluetoothDevice> bonded = adapter.getBondedDevices();
            int count = 0;
            if (bonded != null) {
                for (BluetoothDevice dev : bonded) {
                    if (count >= 20) break;
                    count++;
                    String name = clean(dev.getName());
                    if (name.isEmpty()) name = "Unnamed device";
                    String addr = clean(dev.getAddress());
                    sb.append("\nDEVICE|").append(name).append("|").append(addr);
                }
            }
        } catch (SecurityException se) {
            return "ERR:Bluetooth permission denied";
        } catch (Exception e) {
            return "ERR:" + clean(e.getMessage());
        }
        return sb.toString();
    }

    static String phoneInfo(Context activity) {
        StringBuilder sb = new StringBuilder();
        try {
            TelephonyManager tm = (TelephonyManager) activity.getSystemService(Context.TELEPHONY_SERVICE);
            if (tm == null) return "ERR:Telephony unavailable";
            String operator = clean(tm.getNetworkOperatorName());
            if (operator.isEmpty()) operator = "Unknown";
            String simOp = clean(tm.getSimOperatorName());
            if (simOp.isEmpty()) simOp = "None";
            String simState;
            switch (tm.getSimState()) {
                case TelephonyManager.SIM_STATE_READY: simState = "Ready"; break;
                case TelephonyManager.SIM_STATE_ABSENT: simState = "Absent"; break;
                case TelephonyManager.SIM_STATE_PIN_REQUIRED: simState = "PIN required"; break;
                default: simState = "Other"; break;
            }
            sb.append("Operator|").append(operator)
              .append("\nSIM|").append(simOp).append(" (").append(simState).append(")");
        } catch (Exception e) {
            return "ERR:" + clean(e.getMessage());
        }
        return sb.toString();
    }

    static String sensorsInfo(Context activity) {
        StringBuilder sb = new StringBuilder();
        try {
            SensorManager sm = (SensorManager) activity.getSystemService(Context.SENSOR_SERVICE);
            if (sm == null) return "ERR:SensorManager unavailable";
            List<Sensor> list = sm.getSensorList(Sensor.TYPE_ALL);
            sb.append("TOTAL|").append(list != null ? list.size() : 0);
            int[] keyTypes = new int[]{
                Sensor.TYPE_ACCELEROMETER,
                Sensor.TYPE_GYROSCOPE,
                Sensor.TYPE_MAGNETIC_FIELD,
                Sensor.TYPE_PRESSURE,
                Sensor.TYPE_LIGHT,
                Sensor.TYPE_PROXIMITY,
                Sensor.TYPE_STEP_COUNTER,
                Sensor.TYPE_HEART_RATE,
                Sensor.TYPE_AMBIENT_TEMPERATURE
            };
            String[] keyNames = new String[]{
                "Accelerometer",
                "Gyroscope",
                "Magnetometer",
                "Barometer",
                "Light",
                "Proximity",
                "Step counter",
                "Heart rate",
                "Temperature"
            };
            for (int i = 0; i < keyTypes.length; i++) {
                Sensor s = sm.getDefaultSensor(keyTypes[i]);
                if (s != null) {
                    sb.append("\n").append(keyNames[i]).append("|").append(clean(s.getName()));
                }
            }
        } catch (Exception e) {
            return "ERR:" + clean(e.getMessage());
        }
        return sb.toString();
    }

    static String hardwareCaps(Context activity) {
        StringBuilder sb = new StringBuilder();
        try {
            PackageManager pm = activity.getPackageManager();
            boolean hasMic = pm.hasSystemFeature(PackageManager.FEATURE_MICROPHONE);
            boolean hasCam = pm.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY);
            int backCams = 0;
            int frontCams = 0;
            try {
                CameraManager cm = (CameraManager) activity.getSystemService(Context.CAMERA_SERVICE);
                if (cm != null) {
                    for (String id : cm.getCameraIdList()) {
                        Integer facing = cm.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING);
                        if (facing != null && facing == CameraCharacteristics.LENS_FACING_FRONT) {
                            frontCams++;
                        } else {
                            backCams++;
                        }
                    }
                }
            } catch (Exception ignored) {}
            AudioManager am = (AudioManager) activity.getSystemService(Context.AUDIO_SERVICE);
            int audioOut = 0;
            int audioIn = 0;
            if (am != null && Build.VERSION.SDK_INT >= 23) {
                AudioDeviceInfo[] outs = am.getDevices(AudioManager.GET_DEVICES_OUTPUTS);
                AudioDeviceInfo[] ins = am.getDevices(AudioManager.GET_DEVICES_INPUTS);
                audioOut = outs != null ? outs.length : 0;
                audioIn = ins != null ? ins.length : 0;
            }
            sb.append("Camera|").append(hasCam ? (backCams + " rear, " + frontCams + " front") : "Unavailable")
              .append("\nMicrophone|").append(hasMic ? (audioIn + " input route(s)") : "Unavailable")
              .append("\nAudio outputs|").append(audioOut).append(" route(s)");
        } catch (Exception e) {
            return "ERR:" + clean(e.getMessage());
        }
        return sb.toString();
    }

    private static String clean(String s) {
        if (s == null) return "";
        return s.replace("|", " ").replace("\n", " ").replace("\r", " ").trim();
    }

    private OrrynReports() {}
}
