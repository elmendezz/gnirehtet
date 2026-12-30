package com.elmendezz.gnirehtet.legacy;

import android.app.Activity;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.net.VpnService;
import android.os.Build;
import android.os.Bundle;
import android.animation.ObjectAnimator;
import android.animation.ValueAnimator;
import android.view.View;
import android.view.animation.LinearInterpolator;
import android.widget.Button;
import android.widget.ImageView;
import android.widget.EditText;
import android.widget.TextView;

import com.elmendezz.gnirehtet.GnirehtetService;
import com.elmendezz.gnirehtet.Net;
import com.elmendezz.gnirehtet.Prefs;
import com.elmendezz.gnirehtet.VpnConfiguration;

import java.util.Locale;

/** GUI sencilla con Views del framework (sin AndroidX) para Android 5.0–7.1. */
public class MainActivity extends Activity {

    private static final int VPN_REQUEST_CODE = 0;

    private TextView statusView;
    private TextView statsView;
    private Button toggleButton;
    private EditText dnsView;
    private EditText routesView;
    private boolean pendingStart;

    private final BroadcastReceiver receiver = new BroadcastReceiver() {
        @Override public void onReceive(Context context, Intent intent) {
            render(intent);
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        setContentView(R.layout.activity_main);
        statusView = findViewById(R.id.status);
        statsView = findViewById(R.id.stats);
        toggleButton = findViewById(R.id.toggle);
        dnsView = findViewById(R.id.dns);
        routesView = findViewById(R.id.routes);
        // Icono lateral girando continuamente (versión legacy del blob animado).
        ImageView blob = findViewById(R.id.blobIcon);
        ObjectAnimator spin = ObjectAnimator.ofFloat(blob, "rotation", 0f, 360f);
        spin.setDuration(12000);
        spin.setRepeatCount(ValueAnimator.INFINITE);
        spin.setRepeatMode(ValueAnimator.RESTART);
        spin.setInterpolator(new LinearInterpolator());
        spin.start();

        dnsView.setText(Prefs.getDnsServers(this));
        routesView.setText(Prefs.getRoutes(this));

        toggleButton.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) {
                if (GnirehtetService.isVpnRunning()) {
                    GnirehtetService.stop(MainActivity.this);
                } else {
                    connect();
                }
            }
        });
        render(null);
    }

    @Override
    protected void onStart() {
        super.onStart();
        IntentFilter filter = new IntentFilter(GnirehtetService.ACTION_STATE_CHANGED);
        if (Build.VERSION.SDK_INT >= 33) {
            registerReceiver(receiver, filter, RECEIVER_NOT_EXPORTED);
        } else {
            registerReceiver(receiver, filter);
        }
        render(null);
    }

    @Override
    protected void onStop() {
        unregisterReceiver(receiver);
        super.onStop();
    }

    private void connect() {
        String dns = dnsView.getText().toString().trim();
        String routes = routesView.getText().toString().trim();
        Prefs.setDnsServers(this, dns);
        Prefs.setRoutes(this, routes);
        Intent prepare = VpnService.prepare(this);
        if (prepare == null) {
            GnirehtetService.start(this, buildConfig(dns, routes));
        } else {
            pendingStart = true;
            startActivityForResult(prepare, VPN_REQUEST_CODE);
        }
    }

    private VpnConfiguration buildConfig(String dns, String routes) {
        String[] dnsArr = dns.isEmpty() ? new String[0] : dns.split(",");
        String[] routeArr = routes.isEmpty() ? new String[0] : routes.split(",");
        return new VpnConfiguration(Net.toInetAddresses(dnsArr), Net.toCIDRs(routeArr));
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == VPN_REQUEST_CODE && resultCode == RESULT_OK && pendingStart) {
            GnirehtetService.start(this, buildConfig(
                    dnsView.getText().toString().trim(), routesView.getText().toString().trim()));
        }
        pendingStart = false;
    }

    private void render(Intent intent) {
        String state = intent != null
                ? intent.getStringExtra(GnirehtetService.EXTRA_STATE)
                : GnirehtetService.getCurrentState();
        if (state == null) state = GnirehtetService.STATE_STOPPED;
        long up = intent != null ? intent.getLongExtra(GnirehtetService.EXTRA_BYTES_UP, 0) : 0;
        long down = intent != null ? intent.getLongExtra(GnirehtetService.EXTRA_BYTES_DOWN, 0) : 0;

        boolean running = !GnirehtetService.STATE_STOPPED.equals(state);
        if (GnirehtetService.STATE_CONNECTED.equals(state)) {
            statusView.setText("Conectado al relay del PC");
        } else if (GnirehtetService.STATE_DISCONNECTED.equals(state)) {
            statusView.setText("VPN activa · relay desconectado (reintentando…)");
        } else if (GnirehtetService.STATE_CONNECTING.equals(state)) {
            statusView.setText("Conectando…");
        } else {
            statusView.setText("Desconectado");
        }
        statsView.setText(String.format(Locale.US,
                "Subida al PC: %s\nBajada del PC: %s", fmt(up), fmt(down)));
        toggleButton.setText(running ? "Desconectar" : "Conectar por USB");
    }

    private static String fmt(long n) {
        if (n < 1024) return n + " B";
        if (n < 1024 * 1024) return String.format(Locale.US, "%.1f KiB", n / 1024.0);
        if (n < 1024L * 1024 * 1024) return String.format(Locale.US, "%.1f MiB", n / (1024.0 * 1024.0));
        return String.format(Locale.US, "%.2f GiB", n / (1024.0 * 1024.0 * 1024.0));
    }
}
