package com.elmendezz.gnirehtet;

import android.content.Context;
import android.content.SharedPreferences;

/** Tiny persistence used by both GUIs (last DNS servers / routes chosen by the user). */
public final class Prefs {

    private static final String FILE = "gnirehtet_prefs";
    private static final String KEY_DNS = "dnsServers";
    private static final String KEY_ROUTES = "routes";

    private Prefs() {}

    public static String getDnsServers(Context context) {
        return prefs(context).getString(KEY_DNS, "8.8.8.8");
    }

    public static void setDnsServers(Context context, String value) {
        prefs(context).edit().putString(KEY_DNS, value).apply();
    }

    public static String getRoutes(Context context) {
        return prefs(context).getString(KEY_ROUTES, "");
    }

    public static void setRoutes(Context context, String value) {
        prefs(context).edit().putString(KEY_ROUTES, value).apply();
    }

    private static SharedPreferences prefs(Context context) {
        return context.getSharedPreferences(FILE, Context.MODE_PRIVATE);
    }
}
