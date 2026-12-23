package org.example.reelsynth;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.IBinder;

/** Lets a sequence or a take go on while another app is in front: Android freezes the rest. */
public class PlayService extends Service {
    private static final String CHANNEL = "playing";

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        getSystemService(NotificationManager.class).createNotificationChannel(
                new NotificationChannel(CHANNEL, getString(R.string.playing_channel),
                        NotificationManager.IMPORTANCE_LOW));
        Intent back = new Intent(this, MainActivity.class);
        Notification note = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.ic_playing)
                .setContentTitle(getString(R.string.app_name))
                .setContentText(getString(R.string.playing))
                .setContentIntent(
                        PendingIntent.getActivity(this, 0, back, PendingIntent.FLAG_IMMUTABLE))
                .setOngoing(true)
                .build();
        int type = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK;
        boolean mic = checkSelfPermission(Manifest.permission.RECORD_AUDIO)
                == PackageManager.PERMISSION_GRANTED;
        if (mic && Build.VERSION.SDK_INT >= 30) {
            type |= ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE;
        }
        startForeground(1, note, type);
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
