# ProGuard / R8 rules for Seaow Music Pure Native Android.
# Preserves JNA / UniFFI FFI bridges, Media3 classes, and Coil 3 network fetchers.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.Library { *; }
-keep class * extends com.sun.jna.Structure { *; }
-keep class uniffi.** { *; }
-keep class com.seaow.music.bridge.** { *; }
-dontwarn com.sun.jna.**
-dontwarn java.awt.**
-dontwarn javax.naming.**
-dontwarn org.conscrypt.**
-dontwarn org.openjsse.**
-dontwarn org.bouncycastle.**
