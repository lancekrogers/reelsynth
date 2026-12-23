package org.example.reelsynth;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.NativeActivity;
import android.content.ClipData;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.graphics.Insets;
import android.graphics.Rect;
import android.media.AudioDeviceInfo;
import android.media.AudioManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Process;
import android.provider.OpenableColumns;
import android.util.Log;
import android.view.DisplayCutout;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.window.OnBackInvokedDispatcher;
import androidx.core.content.FileProvider;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;

/** The window the Rust side draws in, and what it asks Android for (src/android/activity.rs). */
public class MainActivity extends NativeActivity {
    private static final String TAG = "reelsynth";
    private static final int PICK = 1;
    private static final int MICROPHONE = 2;
    private static final String REFUSED = "microphone_refused";

    private final List<String> picked = new ArrayList<>();
    private volatile int[] insets = new int[4];
    private volatile boolean busy;
    private volatile boolean asking;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        View view = getWindow().getDecorView();
        view.setOnApplyWindowInsetsListener((v, all) -> {
            insets = edges(all);
            return v.onApplyWindowInsets(all);
        });
        // The keys reach the edges, where Android would take a finger for its back gesture.
        view.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) ->
                v.setSystemGestureExclusionRects(List.of(new Rect(0, 0, r - l, b - t))));
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::leave);
        }
        hideBars();
    }

    /**
     * Closed, as by a swipe in the list of recent apps. The Rust side saved when its window went;
     * the process ends here, as NativeActivity would wait for a thread that never returns.
     */
    @Override
    @SuppressLint("MissingSuperCall")
    protected void onDestroy() {
        stopService(new Intent(this, PlayService.class));
        Process.killProcess(Process.myPid());
    }

    @Override
    public void onWindowFocusChanged(boolean has) {
        super.onWindowFocusChanged(has);
        if (has) hideBars();
    }

    @Override
    protected void onResume() {
        super.onResume();
        stopService(new Intent(this, PlayService.class));
    }

    @Override
    protected void onPause() {
        super.onPause();
        if (!busy) return;
        try {
            startForegroundService(new Intent(this, PlayService.class));
        } catch (IllegalStateException e) {
            Log.w(TAG, "not kept playing in the background", e);
        }
    }

    @SuppressWarnings("deprecation")
    private void hideBars() {
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
            WindowInsetsController bars = getWindow().getInsetsController();
            if (bars == null) return;
            bars.setSystemBarsBehavior(
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            bars.hide(WindowInsets.Type.systemBars());
        } else {
            getWindow().getDecorView().setSystemUiVisibility(
                    View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                            | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        }
    }

    @SuppressWarnings("deprecation")
    private static int[] edges(WindowInsets all) {
        if (Build.VERSION.SDK_INT >= 30) {
            Insets i = all.getInsets(
                    WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            return new int[] {i.left, i.top, i.right, i.bottom};
        }
        DisplayCutout cut = all.getDisplayCutout();
        return new int[] {
            Math.max(all.getSystemWindowInsetLeft(), cut == null ? 0 : cut.getSafeInsetLeft()),
            Math.max(all.getSystemWindowInsetTop(), cut == null ? 0 : cut.getSafeInsetTop()),
            Math.max(all.getSystemWindowInsetRight(), cut == null ? 0 : cut.getSafeInsetRight()),
            Math.max(all.getSystemWindowInsetBottom(), cut == null ? 0 : cut.getSafeInsetBottom()),
        };
    }

    // Called from the Rust side, on its own thread.

    int[] insets() {
        return insets;
    }

    /** Back leaves the app open behind. Before Android 13 it comes as a key, to the Rust side. */
    void leave() {
        runOnUiThread(() -> moveTaskToBack(true));
    }

    void busy(boolean on) {
        busy = on;
        if (!on) stopService(new Intent(this, PlayService.class));
        runOnUiThread(() -> {
            if (on) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        });
    }

    /** 0: yes. 1: the person is being asked, as `ask` starts. 2: refused. */
    int mayRecord(boolean ask) {
        String mic = Manifest.permission.RECORD_AUDIO;
        if (checkSelfPermission(mic) == PackageManager.PERMISSION_GRANTED) return 0;
        if (!ask) return asking ? 1 : 2;
        if (kept().getBoolean(REFUSED, false) && !shouldShowRequestPermissionRationale(mic)) {
            return 2;
        }
        asking = true;
        runOnUiThread(() -> requestPermissions(new String[] {mic}, MICROPHONE));
        return 1;
    }

    private SharedPreferences kept() {
        return getSharedPreferences("app", Context.MODE_PRIVATE);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] answers) {
        if (code != MICROPHONE) return;
        asking = false;
        if (answers.length == 0) return;
        boolean yes = answers[0] == PackageManager.PERMISSION_GRANTED;
        Log.i(TAG, "microphone allowed: " + yes);
        kept().edit().putBoolean(REFUSED, !yes).apply();
    }

    String[] texts(String what) {
        return what.equals("inputs") ? inputs() : takePicked();
    }

    private static int rank(int type) {
        switch (type) {
            case AudioDeviceInfo.TYPE_USB_DEVICE:
            case AudioDeviceInfo.TYPE_USB_HEADSET:
                return 0;
            case AudioDeviceInfo.TYPE_WIRED_HEADSET:
            case AudioDeviceInfo.TYPE_LINE_ANALOG:
                return 1;
            case AudioDeviceInfo.TYPE_BUILTIN_MIC:
                return 2;
            default:
                return -1;
        }
    }

    private static String inputName(AudioDeviceInfo d) {
        switch (rank(d.getType())) {
            case 0:
                return d.getProductName().toString();
            case 1:
                return "Headset or line in";
            default:
                return "Tablet microphone";
        }
    }

    private String[] inputs() {
        AudioManager audio = getSystemService(AudioManager.class);
        List<String> out = new ArrayList<>();
        for (int want = 0; want < 3; want++) {
            List<String> names = new ArrayList<>();
            for (AudioDeviceInfo d : audio.getDevices(AudioManager.GET_DEVICES_INPUTS)) {
                if (rank(d.getType()) != want) continue;
                String name = inputName(d).replaceAll("\\s+", " ").trim();
                names.add(name);
                int same = java.util.Collections.frequency(names, name);
                int[] counts = d.getChannelCounts();
                int most = counts.length == 0 ? 2 : java.util.Arrays.stream(counts).max().getAsInt();
                out.add(d.getId() + "\t" + most + "\t" + (same > 1 ? name + " " + same : name));
            }
        }
        return out.toArray(new String[0]);
    }

    void pickAudio() {
        Intent ask = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("audio/*")
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        startActivityForResult(ask, PICK);
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        if (code != PICK || result != Activity.RESULT_OK || data == null) return;
        List<Uri> chosen = new ArrayList<>();
        ClipData many = data.getClipData();
        if (many != null) {
            for (int i = 0; i < many.getItemCount(); i++) chosen.add(many.getItemAt(i).getUri());
        } else if (data.getData() != null) {
            chosen.add(data.getData());
        }
        new Thread(() -> copyIn(chosen), "import").start();
    }

    /** Copies of the files chosen, each in a folder of its own so that names may repeat. */
    private void copyIn(List<Uri> chosen) {
        List<String> copies = new ArrayList<>();
        for (Uri from : chosen) {
            File to = new File(getCacheDir(), nameOf(from));
            try {
                File inbox = Files.createTempDirectory(getCacheDir().toPath(), "in").toFile();
                to = new File(inbox, nameOf(from));
                try (InputStream in = getContentResolver().openInputStream(from);
                        OutputStream out = Files.newOutputStream(to.toPath())) {
                    if (in == null) throw new IOException("nothing to read");
                    in.transferTo(out);
                }
            } catch (IOException | RuntimeException e) {
                Log.w(TAG, "a chosen file was not copied", e);
                to.delete();
            }
            // One that failed is missing there, and the panel says so by its name.
            copies.add(to.getPath());
        }
        Log.i(TAG, copies.size() + " file(s) chosen");
        synchronized (picked) {
            picked.addAll(copies);
        }
    }

    /** The name another app gives its file, without anything that could leave the folder. */
    private String nameOf(Uri from) {
        String name = null;
        String[] column = {OpenableColumns.DISPLAY_NAME};
        try (Cursor c = getContentResolver().query(from, column, null, null, null)) {
            if (c != null && c.moveToFirst()) name = c.getString(0);
        }
        if (name == null) name = "audio";
        name = name.replaceAll("[/\\\\\\x00-\\x1f]", "_");
        return name.startsWith(".") ? "_" + name : name;
    }

    private String[] takePicked() {
        synchronized (picked) {
            String[] all = picked.toArray(new String[0]);
            picked.clear();
            return all;
        }
    }

    /** `paths` is one path a line. */
    void share(String paths) {
        ArrayList<Uri> uris = new ArrayList<>();
        for (String path : paths.split("\n")) {
            uris.add(FileProvider.getUriForFile(this, getPackageName() + ".share", new File(path)));
        }
        Intent send = new Intent(uris.size() == 1 ? Intent.ACTION_SEND : Intent.ACTION_SEND_MULTIPLE)
                .setType("audio/wav")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        if (uris.size() == 1) send.putExtra(Intent.EXTRA_STREAM, uris.get(0));
        else send.putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris);
        ClipData clip = ClipData.newRawUri(null, uris.get(0));
        for (Uri uri : uris.subList(1, uris.size())) clip.addItem(new ClipData.Item(uri));
        send.setClipData(clip);
        runOnUiThread(() -> startActivity(Intent.createChooser(send, null)));
    }
}
