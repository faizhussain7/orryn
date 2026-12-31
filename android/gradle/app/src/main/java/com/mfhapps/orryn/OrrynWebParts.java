package com.mfhapps.orryn;

import android.os.Handler;
import android.os.Looper;
import android.webkit.WebView;

import androidx.webkit.JavaScriptReplyProxy;
import androidx.webkit.WebViewCompat;
import androidx.webkit.WebViewFeature;

import org.json.JSONArray;

import java.util.ArrayList;
import java.util.Collections;
import java.util.IdentityHashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.WeakHashMap;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

final class OrrynWebParts {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final Set<String> EVERYWHERE = Collections.singleton("*");
    private static final int MOST = 60;
    private static final Map<WebView, OrrynWebParts> ALL = new WeakHashMap<>();

    private static final class Question {
        final long part;
        final CountDownLatch done;
        final Map<Long, String> replies;

        Question(long part, CountDownLatch done, Map<Long, String> replies) {
            this.part = part;
            this.done = done;
            this.replies = replies;
        }
    }

    private final Map<Long, JavaScriptReplyProxy> parts = new LinkedHashMap<>();
    private final Map<JavaScriptReplyProxy, Long> numbers = new IdentityHashMap<>();
    private final Map<Long, Question> questions = new LinkedHashMap<>();
    private long last;
    private long asked;

    private OrrynWebParts() {}

    static boolean watch(WebView web, String guard, String script) {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            return false;
        }
        WebViewCompat.addDocumentStartJavaScript(web, guard, EVERYWHERE);
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            OrrynWebParts own = new OrrynWebParts();
            ALL.put(web, own);
            WebViewCompat.addWebMessageListener(web, "orrynPart", EVERYWHERE, (from, message, origin, main, proxy) -> {
                if (!main) {
                    own.heard(proxy, message.getData());
                }
            });
            WebViewCompat.addDocumentStartJavaScript(web, script, EVERYWHERE);
        }
        return true;
    }

    static void clear(WebView web) {
        OrrynWebParts own = ALL.get(web);
        if (own != null) {
            own.parts.clear();
            own.numbers.clear();
        }
    }

    private long known(JavaScriptReplyProxy proxy) {
        Long number = numbers.get(proxy);
        if (number == null) {
            number = ++last;
            numbers.put(proxy, number);
        }
        if (parts.put(number, proxy) == null && parts.size() > MOST) {
            forget(parts.keySet().iterator().next());
        }
        return number;
    }

    private void forget(long number) {
        JavaScriptReplyProxy gone = parts.remove(number);
        if (gone != null) {
            numbers.remove(gone);
        }
    }

    private void heard(JavaScriptReplyProxy proxy, String text) {
        long part = known(proxy);
        int cut = text == null ? -1 : text.indexOf(' ');
        if (cut < 1) {
            return;
        }
        long number;
        try {
            number = Long.parseLong(text.substring(0, cut));
        } catch (NumberFormatException e) {
            return;
        }
        Question question = questions.get(number);
        if (question != null && question.part == part) {
            questions.remove(number);
            question.replies.put(part, text.substring(cut + 1));
            question.done.countDown();
        }
    }

    private void send(long part, String request, CountDownLatch done, Map<Long, String> replies) {
        long number = ++asked;
        questions.put(number, new Question(part, done, replies));
        try {
            parts.get(part).postMessage(number + " " + request);
        } catch (RuntimeException e) {
            questions.remove(number);
            done.countDown();
        }
    }

    private interface Pick {
        List<Long> from(OrrynWebParts own);
    }

    private static Map<Long, String> ask(WebView web, Pick pick, String request, long wait) throws InterruptedException {
        Map<Long, String> replies = Collections.synchronizedMap(new LinkedHashMap<>());
        CountDownLatch sent = new CountDownLatch(1);
        CountDownLatch[] done = {new CountDownLatch(0)};
        List<Long> chosen = new ArrayList<>();
        MAIN.post(() -> {
            OrrynWebParts own = web == null ? null : ALL.get(web);
            if (own != null) {
                chosen.addAll(pick.from(own));
                done[0] = new CountDownLatch(chosen.size());
                for (long part : chosen) {
                    own.send(part, request, done[0], replies);
                }
            }
            sent.countDown();
        });
        long end = System.currentTimeMillis() + wait;
        if (sent.await(wait, TimeUnit.MILLISECONDS)
                && !done[0].await(Math.max(1, end - System.currentTimeMillis()), TimeUnit.MILLISECONDS)) {
            MAIN.post(() -> {
                OrrynWebParts own = ALL.get(web);
                if (own != null) {
                    own.questions.values().removeIf(question -> question.done == done[0]);
                    chosen.stream().filter(part -> !replies.containsKey(part)).forEach(own::forget);
                }
            });
        }
        return new LinkedHashMap<>(replies);
    }

    static String one(WebView web, long part, String request, long wait) throws Exception {
        String reply = ask(web, own -> own.parts.containsKey(part) ? List.of(part) : List.of(), request, wait).get(part);
        if (reply == null) {
            throw new IllegalStateException("That part of the page did not answer");
        }
        return reply;
    }

    static String every(WebView web, String request, long wait) throws Exception {
        JSONArray all = new JSONArray();
        for (Map.Entry<Long, String> reply : ask(web, own -> new ArrayList<>(own.parts.keySet()), request, wait).entrySet()) {
            all.put(new JSONArray().put(reply.getKey()).put(reply.getValue()));
        }
        return all.toString();
    }
}
