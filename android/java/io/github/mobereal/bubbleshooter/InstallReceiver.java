package io.github.mobereal.bubbleshooter;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.util.Log;

/** Hears from Android how installing an update is going. Only Android can call it. */
public class InstallReceiver extends BroadcastReceiver {
    @Override
    @SuppressWarnings("deprecation") // the replacement needs Android 13
    public void onReceive(Context context, Intent intent) {
        int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (status == PackageInstaller.STATUS_SUCCESS) {
            return;
        }
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            // Android wants to ask the player, in a window of its own.
            Intent ask = intent.getParcelableExtra(Intent.EXTRA_INTENT);
            if (ask != null) {
                context.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                return;
            }
        }
        Log.w("BubbleShooter", "not installed: " + intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE));
        try {
            MainActivity.nativeInstallStopped(status == PackageInstaller.STATUS_FAILURE_ABORTED);
        } catch (UnsatisfiedLinkError e) {
            Log.i("BubbleShooter", "the game has closed since");
        }
    }
}
