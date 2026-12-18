# ProGuard / R8 rules for Seaow Music Native Android (Tier B).
# Preserves JNA / UniFFI FFI bridges and @JavascriptInterface contracts.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.Library { *; }
-keep class * extends com.sun.jna.Structure { *; }
-keep class uniffi.** { *; }
-keep class com.seaow.music.bridge.** { *; }
-keepattributes JavascriptInterface
-keepclassmembers class com.seaow.music.AndroidWebViewBridge {
    @android.webkit.JavascriptInterface <methods>;
}
