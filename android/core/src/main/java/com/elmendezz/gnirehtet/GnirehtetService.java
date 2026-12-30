/*
 * Copyright (C) 2017 Genymobile
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 *
 * Modified by elmendezz: state broadcasts for the GUI, traffic counters,
 * connectivity callback that forces an immediate relay reconnection when the
 * underlying network changes, and metered-network opt-out (API 29+).
 */

package com.elmendezz.gnirehtet;

import android.content.Context;
import android.content.Intent;
import android.net.ConnectivityManager;
import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.Network;
import android.net.VpnService;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.Message;
import android.os.ParcelFileDescriptor;
import android.util.Log;

import com.elmendezz.gnirehtet.core.R;

import java.io.IOException;
import java.net.InetAddress;
import java.util.List;

public class GnirehtetService extends VpnService {

    public static final boolean VERBOSE = false;

    public static final String ACTION_START_VPN = "com.elmendezz.gnirehtet.START_VPN";
    public static final String ACTION_CLOSE_VPN = "com.elmendezz.gnirehtet.CLOSE_VPN";

    /** Broadcast (same package only) whenever the tunnel state or counters change. */
    public static final String ACTION_STATE_CHANGED = "com.elmendezz.gnirehtet.STATE_CHANGED";
    public static final String EXTRA_STATE = "state";
    public static final String EXTRA_BYTES_UP = "bytesUp";
    public static final String EXTRA_BYTES_DOWN = "bytesDown";
    public static final String EXTRA_CONNECTED_SINCE = "connectedSince";
    public static final String EXTRA_RELAY_CONNECTED = "relayConnected";

    public static final String STATE_STOPPED = "STOPPED";
    public static final String STATE_CONNECTING = "CONNECTING";
    public static final String STATE_CONNECTED = "CONNECTED";
    public static final String STATE_DISCONNECTED = "DISCONNECTED";

    private static final String EXTRA_VPN_CONFIGURATION = "vpnConfiguration";
    private static final String TAG = GnirehtetService.class.getSimpleName();

    private static final InetAddress VPN_ADDRESS = Net.toInetAddress(new byte[] {10, 0, 0, 2});
    // magic value: higher (like 0x8000 or 0xffff) or lower (like 1500) values show poorer performances
    private static final int MTU = 0x4000;
    private static final int STATS_INTERVAL_MS = 2000;

    // Snapshot readable synchronously by the in-process GUI (activities).
    private static volatile String currentState = STATE_STOPPED;
    private static volatile long connectedSince = 0;
    private static volatile boolean relayConnected = false;

    public static String getCurrentState() { return currentState; }
    public static long getConnectedSince() { return connectedSince; }
    public static boolean isRelayConnected() { return relayConnected; }
    public static boolean isVpnRunning() { return !STATE_STOPPED.equals(currentState); }

    private final Notifier notifier = new Notifier(this);
    private final Handler handler = new RelayTunnelConnectionStateHandler(this);
    private final Handler statsHandler = new Handler(Looper.getMainLooper());
    private final Runnable statsRunnable = new Runnable() {
        @Override public void run() {
            broadcastState();
            statsHandler.postDelayed(this, STATS_INTERVAL_MS);
        }
    };

    private ParcelFileDescriptor vpnInterface = null;
    private Forwarder forwarder;
    private ConnectivityManager.NetworkCallback networkCallback;

    public static void start(Context context, VpnConfiguration config) {
        Intent intent = new Intent(context, GnirehtetService.class);
        intent.setAction(ACTION_START_VPN);
        intent.putExtra(GnirehtetService.EXTRA_VPN_CONFIGURATION, config);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            context.startForegroundService(intent);
        } else {
            context.startService(intent);
        }
    }

    public static void stop(Context context) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            context.startForegroundService(createStopIntent(context));
        } else {
            context.startService(createStopIntent(context));
        }
    }

    static Intent createStopIntent(Context context) {
        Intent intent = new Intent(context, GnirehtetService.class);
        intent.setAction(ACTION_CLOSE_VPN);
        return intent;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent.getAction();
        Log.d(TAG, "Received request " + action);
        if (ACTION_START_VPN.equals(action)) {
            if (isRunning()) {
                Log.d(TAG, "VPN already running, ignore START request");
            } else {
                VpnConfiguration config = intent.getParcelableExtra(EXTRA_VPN_CONFIGURATION);
                if (config == null) {
                    config = new VpnConfiguration();
                }
                startVpn(config);
            }
        } else if (ACTION_CLOSE_VPN.equals(action)) {
            close();
        }
        return START_NOT_STICKY;
    }

    private boolean isRunning() {
        return vpnInterface != null;
    }

    private void startVpn(VpnConfiguration config) {
        currentState = STATE_CONNECTING;
        connectedSince = System.currentTimeMillis();
        relayConnected = false;
        notifier.start();
        if (setupVpn(config)) {
            startForwarding();
            registerNetworkCallback();
            statsHandler.post(statsRunnable);
            broadcastState();
        } else {
            currentState = STATE_STOPPED;
            notifier.stop();
            broadcastState();
        }
    }

    @SuppressWarnings("checkstyle:MagicNumber")
    private boolean setupVpn(VpnConfiguration config) {
        Builder builder = new Builder();
        builder.addAddress(VPN_ADDRESS, 32);
        builder.setSession(getString(R.string.app_name));

        CIDR[] routes = config.getRoutes();
        if (routes.length == 0) {
            // no routes defined, redirect the whole network traffic
            builder.addRoute("0.0.0.0", 0);
        } else {
            for (CIDR route : routes) {
                builder.addRoute(route.getAddress(), route.getPrefixLength());
            }
        }

        InetAddress[] dnsServers = config.getDnsServers();
        if (dnsServers.length == 0) {
            // no DNS server defined, use Google DNS
            builder.addDnsServer("8.8.8.8");
        } else {
            for (InetAddress dnsServer : dnsServers) {
                builder.addDnsServer(dnsServer);
            }
        }

        // non-blocking by default, but FileChannel is not selectable, that's stupid!
        // so switch to synchronous I/O to avoid polling
        builder.setBlocking(true);
        builder.setMtu(MTU);
        if (Build.VERSION.SDK_INT >= 29) {
            // let apps treat this VPN as non-metered (avoids background-data restrictions)
            builder.setMetered(false);
        }

        vpnInterface = builder.establish();
        if (vpnInterface == null) {
            Log.w(TAG, "VPN starting failed, please retry");
            // establish() may return null if the application is not prepared or is revoked
            return false;
        }

        setAsUndernlyingNetwork();
        return true;
    }

    @SuppressWarnings("checkstyle:MagicNumber")
    private void setAsUndernlyingNetwork() {
        if (Build.VERSION.SDK_INT >= 22) {
            Network vpnNetwork = findVpnNetwork();
            if (vpnNetwork != null) {
                // so that applications knows that network is available
                setUnderlyingNetworks(new Network[] {vpnNetwork});
            }
        } else {
            Log.w(TAG, "Cannot set underlying network, API version " + Build.VERSION.SDK_INT + " < 22");
        }
    }

    private Network findVpnNetwork() {
        ConnectivityManager cm = (ConnectivityManager) getSystemService(Context.CONNECTIVITY_SERVICE);
        if (cm == null) return null;
        Network[] networks = cm.getAllNetworks();
        for (Network network : networks) {
            LinkProperties linkProperties = cm.getLinkProperties(network);
            if (linkProperties == null) continue;
            List<LinkAddress> addresses = linkProperties.getLinkAddresses();
            for (LinkAddress addr : addresses) {
                if (addr.getAddress().equals(VPN_ADDRESS)) {
                    return network;
                }
            }
        }
        return null;
    }

    /**
     * When the underlying network changes (Wi-Fi <-> mobile, loss/regain), drop the relay
     * tunnel immediately so it reconnects now instead of waiting for a failed packet.
     */
    private void registerNetworkCallback() {
        if (Build.VERSION.SDK_INT < 24) return;
        try {
            ConnectivityManager cm = (ConnectivityManager) getSystemService(Context.CONNECTIVITY_SERVICE);
            if (cm == null) return;
            networkCallback = new ConnectivityManager.NetworkCallback() {
                @Override public void onAvailable(Network network) { forceReconnect("network available"); }
                @Override public void onLost(Network network) { forceReconnect("network lost"); }
                @Override public void onLinkPropertiesChanged(Network network, LinkProperties p) { forceReconnect("link changed"); }
            };
            cm.registerDefaultNetworkCallback(networkCallback);
        } catch (Exception e) {
            Log.w(TAG, "Cannot register network callback", e);
            networkCallback = null;
        }
    }

    private void unregisterNetworkCallback() {
        if (networkCallback != null && Build.VERSION.SDK_INT >= 24) {
            try {
                ConnectivityManager cm = (ConnectivityManager) getSystemService(Context.CONNECTIVITY_SERVICE);
                if (cm != null) cm.unregisterNetworkCallback(networkCallback);
            } catch (Exception ignored) {
                // already unregistered
            }
            networkCallback = null;
        }
    }

    private void forceReconnect(String why) {
        if (isRunning() && forwarder != null) {
            Log.d(TAG, "Forcing relay reconnect: " + why);
            forwarder.reconnect();
        }
    }

    private void startForwarding() {
        forwarder = new Forwarder(this, vpnInterface.getFileDescriptor(), new RelayTunnelListener(handler));
        forwarder.forward();
    }

    public long getBytesUp() { return forwarder != null ? forwarder.getBytesUp() : 0; }
    public long getBytesDown() { return forwarder != null ? forwarder.getBytesDown() : 0; }

    void broadcastState() {
        Intent intent = new Intent(ACTION_STATE_CHANGED);
        intent.setPackage(getPackageName());
        intent.putExtra(EXTRA_STATE, currentState);
        intent.putExtra(EXTRA_BYTES_UP, getBytesUp());
        intent.putExtra(EXTRA_BYTES_DOWN, getBytesDown());
        intent.putExtra(EXTRA_CONNECTED_SINCE, connectedSince);
        intent.putExtra(EXTRA_RELAY_CONNECTED, relayConnected);
        sendBroadcast(intent);
    }

    private void close() {
        if (!isRunning()) {
            // already closed
            return;
        }

        statsHandler.removeCallbacks(statsRunnable);
        unregisterNetworkCallback();
        notifier.stop();

        try {
            forwarder.stop();
            forwarder = null;
            vpnInterface.close();
            vpnInterface = null;
        } catch (IOException e) {
            Log.w(TAG, "Cannot close VPN file descriptor", e);
        }
        currentState = STATE_STOPPED;
        relayConnected = false;
        connectedSince = 0;
        broadcastState();
    }

    @Override
    public void onRevoke() {
        Log.w(TAG, "VPN revoked by the system");
        close();
        super.onRevoke();
    }

    @Override
    public void onDestroy() {
        statsHandler.removeCallbacks(statsRunnable);
        unregisterNetworkCallback();
        super.onDestroy();
    }

    private static final class RelayTunnelConnectionStateHandler extends Handler {

        private final GnirehtetService vpnService;

        private RelayTunnelConnectionStateHandler(GnirehtetService vpnService) {
            this.vpnService = vpnService;
        }

        @Override
        public void handleMessage(Message message) {
            if (!vpnService.isRunning()) {
                // if the VPN is not running anymore, ignore obsolete events
                return;
            }
            switch (message.what) {
                case RelayTunnelListener.MSG_RELAY_TUNNEL_CONNECTED:
                    Log.d(TAG, "Relay tunnel connected");
                    vpnService.notifier.setFailure(false);
                    relayConnected = true;
                    currentState = STATE_CONNECTED;
                    break;
                case RelayTunnelListener.MSG_RELAY_TUNNEL_DISCONNECTED:
                    Log.d(TAG, "Relay tunnel disconnected");
                    vpnService.notifier.setFailure(true);
                    relayConnected = false;
                    if (!STATE_STOPPED.equals(currentState)) {
                        currentState = STATE_DISCONNECTED;
                    }
                    break;
                default:
            }
            vpnService.broadcastState();
        }
    }
}
