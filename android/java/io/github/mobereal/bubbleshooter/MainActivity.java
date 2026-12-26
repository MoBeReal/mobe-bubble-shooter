package io.github.mobereal.bubbleshooter;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.graphics.Color;
import android.graphics.Rect;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.system.ErrnoException;
import android.system.Os;
import android.util.Log;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowManager;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.file.Files;
import java.util.Arrays;
import java.util.List;
import quad_native.QuadNative;

/**
 * The Android shell around the Rust game. It opens a full-screen surface and
 * passes on touches, the Back button, the sizes of the system bars, and
 * whether the app is visible. It also downloads and installs updates when the
 * game asks. Everything else is in the Rust code.
 */
public class MainActivity extends Activity implements SurfaceHolder.Callback {
    // Implemented in src/platform.rs.
    private static native void nativeFocus(boolean focused);
    private static native void nativeVisible(boolean visible);
    private static native void nativeInsets(int top, int bottom);
    private static native void nativeWork();
    static native void nativeInstallStopped(boolean cancelled);

    @Override
    public void onCreate(Bundle state) {
        super.onCreate(state);
        try {
            // The game saves under XDG_DATA_HOME; point it at private storage.
            Os.setenv("XDG_DATA_HOME", getFilesDir().getAbsolutePath(), true);
            // Downloaded updates go in the temporary folder.
            Os.setenv("TMPDIR", getCacheDir().getAbsolutePath(), true);
        } catch (ErrnoException e) {
            Log.w("BubbleShooter", "progress can't be saved", e);
        }
        System.loadLibrary("bubbleshooter");
        drawBehindSystemBars();

        GameView view = new GameView();
        setContentView(view);
        QuadNative.activityOnCreate(this);
    }

    private void drawBehindSystemBars() {
        Window w = getWindow();
        w.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS);
        w.setStatusBarColor(Color.TRANSPARENT);
        w.setNavigationBarColor(Color.TRANSPARENT);
        w.getDecorView().setSystemUiVisibility(
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        if (Build.VERSION.SDK_INT >= 29) {
            // No grey strip behind the navigation buttons.
            try {
                Window.class.getMethod("setNavigationBarContrastEnforced", boolean.class).invoke(w, false);
            } catch (ReflectiveOperationException e) {
                Log.i("BubbleShooter", "navigation bar keeps its background");
            }
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        nativeVisible(true);
        QuadNative.activityOnResume();
    }

    @Override
    protected void onPause() {
        super.onPause();
        nativeVisible(false);
        QuadNative.activityOnPause();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        // The game keeps one set of global state per process, so start fresh
        // next time. Progress is already saved.
        android.os.Process.killProcess(android.os.Process.myPid());
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        nativeFocus(focused);
    }

    /** Called from the game: Back on the main menu goes to the home screen. */
    public void leave() {
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                moveTaskToBack(true);
            }
        });
    }

    /** Called from the game: runs its background job on a new thread. */
    public void startWork() {
        new Thread(new Runnable() {
            @Override
            public void run() {
                nativeWork();
            }
        }).start();
    }

    /** Called from the game's background job. Returns null if anything goes wrong. */
    public byte[] download(String url, int limit) {
        HttpURLConnection connection = null;
        try {
            connection = (HttpURLConnection) new URL(url).openConnection();
            connection.setConnectTimeout(20000);
            connection.setReadTimeout(20000);
            connection.setUseCaches(false);
            connection.setRequestProperty("User-Agent", "MoBeBubbleShooter");
            if (connection.getResponseCode() != 200) {
                return null;
            }
            ByteArrayOutputStream all = new ByteArrayOutputStream();
            try (InputStream in = connection.getInputStream()) {
                byte[] part = new byte[64 * 1024];
                for (int n = in.read(part); n >= 0; n = in.read(part)) {
                    all.write(part, 0, n);
                    if (all.size() > limit) {
                        return null;
                    }
                }
            }
            return all.toByteArray();
        } catch (IOException | RuntimeException e) {
            Log.i("BubbleShooter", "can't download " + url, e);
            return null;
        } finally {
            if (connection != null) {
                connection.disconnect();
            }
        }
    }

    /**
     * Called from the game: installs a new version of this app. Android asks
     * the player first, unless it's version 12 or later and they've already
     * allowed this app to install apps. It only accepts a file signed with the
     * same key. InstallReceiver hears how it goes.
     */
    public void install(final String path) {
        new Thread(new Runnable() {
            @Override
            public void run() {
                try {
                    commitInstall(new File(path));
                } catch (IOException | RuntimeException e) {
                    Log.w("BubbleShooter", "can't install the update", e);
                    nativeInstallStopped(false);
                }
            }
        }).start();
    }

    private void commitInstall(File apk) throws IOException {
        PackageInstaller installer = getPackageManager().getPackageInstaller();
        for (PackageInstaller.SessionInfo unfinished : installer.getMySessions()) {
            installer.abandonSession(unfinished.getSessionId());
        }
        PackageInstaller.SessionParams params =
                new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        params.setAppPackageName(getPackageName());
        if (Build.VERSION.SDK_INT >= 31) {
            params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        }
        int id = installer.createSession(params);
        try (PackageInstaller.Session session = installer.openSession(id)) {
            try (OutputStream out = session.openWrite("app", 0, apk.length())) {
                Files.copy(apk.toPath(), out);
                session.fsync(out);
            }
            // Android fills in the result, so it must be able to change the intent.
            int flags = PendingIntent.FLAG_UPDATE_CURRENT
                    | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
            Intent result = new Intent(this, InstallReceiver.class);
            session.commit(PendingIntent.getBroadcast(this, id, result, flags).getIntentSender());
        } catch (IOException | RuntimeException e) {
            installer.abandonSession(id);
            throw e;
        }
    }

    /** Called from the game: opens a web page. */
    public void openPage(final String url) {
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
                } catch (ActivityNotFoundException e) {
                    Log.w("BubbleShooter", "there's no browser");
                }
            }
        });
    }

    // miniquad looks these up by name and crashes if one is missing. The game
    // only uses the last: it always fills the screen and has no text entry.
    public void setFullScreen(boolean fullscreen) {}

    public void showKeyboard(boolean show) {}

    public String getClipboardText() {
        return null;
    }

    /** Called from the game, on its own thread, to copy a daily result. */
    public void setClipboardText(final String text) {
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                ClipboardManager clipboard = (ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
                clipboard.setPrimaryClip(ClipData.newPlainText("Bubble Shooter", text));
            }
        });
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        int key = event.getKeyCode();
        boolean forGame = key == KeyEvent.KEYCODE_BACK || !event.isSystem();
        if (!forGame) {
            return super.dispatchKeyEvent(event); // volume and the like
        }
        if (event.getAction() == KeyEvent.ACTION_DOWN && event.getRepeatCount() == 0) {
            QuadNative.surfaceOnKeyDown(key);
        } else if (event.getAction() == KeyEvent.ACTION_UP) {
            QuadNative.surfaceOnKeyUp(key);
        }
        return true;
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        QuadNative.surfaceOnSurfaceCreated(holder.getSurface());
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        QuadNative.surfaceOnSurfaceChanged(holder.getSurface(), width, height);
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        QuadNative.surfaceOnSurfaceDestroyed(holder.getSurface());
    }

    private class GameView extends SurfaceView {
        // Touch phases as miniquad numbers them.
        private static final int MOVED = 0, ENDED = 1, STARTED = 2, CANCELLED = 3;

        GameView() {
            super(MainActivity.this);
            getHolder().addCallback(MainActivity.this);
            setFocusable(true);
            setFocusableInTouchMode(true);
            requestFocus();
        }

        @Override
        @SuppressWarnings("deprecation") // the replacement needs Android 11
        public WindowInsets onApplyWindowInsets(WindowInsets insets) {
            nativeInsets(insets.getSystemWindowInsetTop(), insets.getSystemWindowInsetBottom());
            return insets;
        }

        @Override
        protected void onLayout(boolean changed, int l, int t, int r, int b) {
            super.onLayout(changed, l, t, r, b);
            if (Build.VERSION.SDK_INT >= 29) {
                // Sliding in from the screen's edge normally means Back. Ask
                // Android to leave the aiming area to the game (it allows this
                // for up to 200dp of each edge).
                int size = (int) (200 * getResources().getDisplayMetrics().density);
                int bottom = (int) ((b - t) * 0.76f);
                List<Rect> area = Arrays.asList(new Rect(0, bottom - size, r - l, bottom));
                try {
                    View.class.getMethod("setSystemGestureExclusionRects", List.class).invoke(this, area);
                } catch (ReflectiveOperationException e) {
                    Log.i("BubbleShooter", "edge swipes stay with the system");
                }
            }
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            int i = e.getActionIndex();
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                case MotionEvent.ACTION_POINTER_DOWN:
                    send(e, i, STARTED);
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_POINTER_UP:
                    send(e, i, ENDED);
                    break;
                case MotionEvent.ACTION_MOVE:
                    for (int p = 0; p < e.getPointerCount(); p++) {
                        send(e, p, MOVED);
                    }
                    break;
                case MotionEvent.ACTION_CANCEL:
                    for (int p = 0; p < e.getPointerCount(); p++) {
                        send(e, p, CANCELLED);
                    }
                    break;
                default:
                    break;
            }
            return true;
        }

        private void send(MotionEvent e, int index, int phase) {
            QuadNative.surfaceOnTouch(e.getPointerId(index), phase, e.getX(index), e.getY(index));
        }
    }
}
