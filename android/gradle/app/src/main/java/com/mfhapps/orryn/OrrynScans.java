package com.mfhapps.orryn;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.graphics.Rect;
import android.graphics.pdf.PdfRenderer;
import android.os.ParcelFileDescriptor;
import android.system.Os;
import android.util.Base64;

import com.google.android.gms.tasks.Tasks;
import com.google.mlkit.vision.common.InputImage;
import com.google.mlkit.vision.text.Text;
import com.google.mlkit.vision.text.TextRecognition;
import com.google.mlkit.vision.text.TextRecognizer;
import com.google.mlkit.vision.text.latin.TextRecognizerOptions;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.util.concurrent.TimeUnit;

final class OrrynScans {
    private static final int QUALITY = 88;
    private static final long PATIENCE = 30;

    private OrrynScans() {}

    static JSONArray pages(String pdf, int most, int longest) throws Exception {
        FileDescriptor memory = Os.memfd_create("scan", 0);
        try (FileOutputStream file = new FileOutputStream(memory)) {
            file.write(Base64.decode(pdf, Base64.DEFAULT));
            JSONArray drawn = new JSONArray();
            try (PdfRenderer renderer = new PdfRenderer(ParcelFileDescriptor.dup(memory))) {
                for (int at = 0; at < Math.min(most, renderer.getPageCount()); at++) {
                    try (PdfRenderer.Page page = renderer.openPage(at)) {
                        drawn.put(draw(page, longest));
                    }
                }
            } catch (SecurityException locked) {
                throw new IllegalStateException("locked", locked);
            }
            return drawn;
        }
    }

    private static String draw(PdfRenderer.Page page, int longest) {
        float scale = (float) longest / Math.max(page.getWidth(), page.getHeight());
        Bitmap picture = Bitmap.createBitmap(
                Math.max(1, Math.round(page.getWidth() * scale)),
                Math.max(1, Math.round(page.getHeight() * scale)),
                Bitmap.Config.ARGB_8888);
        try {
            picture.eraseColor(Color.WHITE);
            page.render(picture, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
            ByteArrayOutputStream jpeg = new ByteArrayOutputStream();
            picture.compress(Bitmap.CompressFormat.JPEG, QUALITY, jpeg);
            return Base64.encodeToString(jpeg.toByteArray(), Base64.NO_WRAP);
        } finally {
            picture.recycle();
        }
    }

    static JSONArray words(String picture) throws Exception {
        byte[] bytes = Base64.decode(picture, Base64.DEFAULT);
        Bitmap opened = BitmapFactory.decodeByteArray(bytes, 0, bytes.length);
        if (opened == null) {
            throw new IllegalArgumentException("That picture could not be opened");
        }
        try (TextRecognizer reader = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)) {
            Text found = Tasks.await(
                    reader.process(InputImage.fromBitmap(opened, 0)), PATIENCE, TimeUnit.SECONDS);
            JSONArray lines = new JSONArray();
            for (Text.TextBlock block : found.getTextBlocks()) {
                for (Text.Line line : block.getLines()) {
                    Rect place = line.getBoundingBox();
                    if (place != null) {
                        lines.put(new JSONObject()
                                .put("text", line.getText())
                                .put("left", place.left)
                                .put("top", place.top)
                                .put("high", place.height()));
                    }
                }
            }
            return lines;
        } finally {
            opened.recycle();
        }
    }
}
